//! The hub's admin page (phase PHS-20261126-f3e51h item 18, ADR-0082), end to end on
//! loopback: an enrolment link from the control service, a passkey registered with it by a
//! software authenticator holding a discoverable P-256 credential as a phone's or a Mac's
//! passkey provider does, signing in with it without a name, and the page's calls held to
//! the policies as the person signed in.

mod common;

use std::sync::Arc;

use openssl::bn::{BigNum, BigNumContext};
use openssl::ec::{EcGroup, EcKey};
use openssl::ecdsa::EcdsaSig;
use openssl::nid::Nid;
use openssl::pkey::Private;
use reqwest::StatusCode;
use saarthi_hub::claude_tokens::ClaudeTokens;
use saarthi_hub::db::Db;
use saarthi_hub::live::Live;
use saarthi_hub::node_service::Hub;
use saarthi_hub::tokens::Tokens;
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn b64(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn unb64(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).unwrap()
}

/// CBOR's item head: a major type and a length or value.
fn head(major: u8, n: u64) -> Vec<u8> {
    let m = major << 5;
    match n {
        0..24 => vec![m | n as u8],
        24..256 => vec![m | 24, n as u8],
        256..65536 => [vec![m | 25], (n as u16).to_be_bytes().to_vec()].concat(),
        _ => [vec![m | 26], (n as u32).to_be_bytes().to_vec()].concat(),
    }
}
fn neg(n: i64) -> Vec<u8> {
    head(1, (-1 - n) as u64)
}
fn bstr(b: &[u8]) -> Vec<u8> {
    [head(2, b.len() as u64), b.to_vec()].concat()
}
fn tstr(s: &str) -> Vec<u8> {
    [head(3, s.len() as u64), s.as_bytes().to_vec()].concat()
}

/// A platform authenticator with one discoverable credential and user verification.
struct Authenticator {
    key: EcKey<Private>,
    id: Vec<u8>,
    user: Vec<u8>,
    rp_id: String,
    counter: u32,
}

const UP_UV: u8 = 0x01 | 0x04;

impl Authenticator {
    fn client_data(kind: &str, options: &Value, origin: &str) -> Vec<u8> {
        let challenge = options["publicKey"]["challenge"].as_str().unwrap();
        json!({"type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false}).to_string().into_bytes()
    }

    /// `navigator.credentials.create`: a new key pair for the relying party and user in
    /// `options`, attested with "none".
    fn create(options: &Value, origin: &str) -> (Self, Value) {
        let pk = &options["publicKey"];
        assert_eq!(pk["authenticatorSelection"]["residentKey"], "required", "sign-in without a name needs a discoverable credential");
        assert_eq!(pk["authenticatorSelection"]["userVerification"], "required");
        let rp_id = pk["rp"]["id"].as_str().unwrap().to_string();
        let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).unwrap();
        let key = EcKey::generate(&group).unwrap();
        let (mut x, mut y) = (BigNum::new().unwrap(), BigNum::new().unwrap());
        key.public_key().affine_coordinates(&group, &mut x, &mut y, &mut BigNumContext::new().unwrap()).unwrap();
        let mut id = [0u8; 16];
        openssl::rand::rand_bytes(&mut id).unwrap();
        let mut a = Self { key, id: id.to_vec(), user: unb64(pk["user"]["id"].as_str().unwrap()), rp_id, counter: 0 };
        // COSE_Key: kty EC2, alg ES256, crv P-256, x, y.
        let cose = [
            head(5, 5),
            head(0, 1), head(0, 2),
            head(0, 3), neg(-7),
            neg(-1), head(0, 1),
            neg(-2), bstr(&x.to_vec_padded(32).unwrap()),
            neg(-3), bstr(&y.to_vec_padded(32).unwrap()),
        ]
        .concat();
        let auth_data = [
            a.auth_data(0x40 | UP_UV),
            vec![0; 16],
            (a.id.len() as u16).to_be_bytes().to_vec(),
            a.id.clone(),
            cose,
        ]
        .concat();
        let attestation = [head(5, 3), tstr("fmt"), tstr("none"), tstr("attStmt"), head(5, 0), tstr("authData"), bstr(&auth_data)].concat();
        let cred = json!({
            "id": b64(&a.id), "rawId": b64(&a.id), "type": "public-key",
            "response": {
                "clientDataJSON": b64(&Self::client_data("webauthn.create", options, origin)),
                "attestationObject": b64(&attestation),
                "transports": ["internal"],
            },
            "extensions": {},
        });
        a.counter = 1;
        (a, cred)
    }

    fn auth_data(&self, flags: u8) -> Vec<u8> {
        [Sha256::digest(self.rp_id.as_bytes()).to_vec(), vec![flags], self.counter.to_be_bytes().to_vec()].concat()
    }

    /// `navigator.credentials.get` with no credentials named: the authenticator offers the
    /// one it holds for the relying party, with its user handle.
    fn get(&mut self, options: &Value, origin: &str) -> Value {
        let pk = &options["publicKey"];
        assert_eq!(pk["rpId"], self.rp_id.as_str());
        assert!(pk["allowCredentials"].as_array().is_none_or(|a| a.is_empty()), "a sign-in by passkey names no credentials");
        self.counter += 1;
        let client_data = Self::client_data("webauthn.get", options, origin);
        let auth_data = self.auth_data(UP_UV);
        let signed = [auth_data.clone(), Sha256::digest(&client_data).to_vec()].concat();
        let sig = EcdsaSig::sign(&Sha256::digest(&signed), &self.key).unwrap().to_der().unwrap();
        json!({
            "id": b64(&self.id), "rawId": b64(&self.id), "type": "public-key",
            "response": {
                "clientDataJSON": b64(&client_data), "authenticatorData": b64(&auth_data),
                "signature": b64(&sig), "userHandle": b64(&self.user),
            },
            "extensions": {},
        })
    }
}

/// The admin page as a browser on it calls it: from its origin, with its cookie.
struct Page {
    http: reqwest::Client,
    origin: String,
    base: String,
    cookie: Option<String>,
}

impl Page {
    async fn call(&mut self, method: reqwest::Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut r = self.http.request(method.clone(), format!("{}{path}", self.base));
        if method != reqwest::Method::GET {
            r = r.header("origin", &self.origin);
        }
        if let Some(c) = &self.cookie {
            r = r.header("cookie", format!("saarthi_admin={c}"));
        }
        if let Some(b) = body {
            r = r.json(&b);
        }
        let response = r.send().await.unwrap();
        if let Some(set) = response.headers().get("set-cookie") {
            let set = set.to_str().unwrap();
            for attr in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/"] {
                assert!(set.contains(attr), "{set} lacks {attr}");
            }
            let value = set.split(';').next().unwrap().strip_prefix("saarthi_admin=").unwrap();
            self.cookie = (!value.is_empty()).then(|| value.to_string());
        }
        let status = response.status();
        (status, response.json().await.unwrap_or(Value::Null))
    }
    async fn get(&mut self, path: &str) -> (StatusCode, Value) {
        self.call(reqwest::Method::GET, path, None).await
    }
    async fn post(&mut self, path: &str, body: Value) -> (StatusCode, Value) {
        self.call(reqwest::Method::POST, path, Some(body)).await
    }
}

fn req<T>(body: T) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", "Bearer t-client".parse().unwrap());
    r
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_enrolled_from_a_one_time_link_signs_the_owner_in_and_the_page_is_held_to_the_policies() {
    let dir = tempfile::tempdir().unwrap();
    let admin_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://localhost:{}", admin_listener.local_addr().unwrap().port());
    let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
    let authz = saarthi_hub::authz::Authz::new(saarthi_hub::authz::DEFAULT_POLICIES, Tokens::parse(common::CLIENT_TOKENS).unwrap().names(), []).unwrap();
    authz.record_refusals(db.clone());
    let hub = Hub {
        notifier: Arc::new(saarthi_hub::notify::Notifier::new(None, db.clone(), Vec::new())),
        activity: saarthi_hub::activity::Activity::new(db.clone()),
        db: db.clone(),
        node_tokens: Arc::new(Tokens::parse(common::TOKENS).unwrap()),
        client_tokens: Arc::new(Tokens::parse(common::CLIENT_TOKENS).unwrap()),
        claude_tokens: Arc::new(ClaudeTokens::parse("").unwrap()),
        claude_api: Arc::new(saarthi_hub::claude_api::ClaudeApi::new(saarthi_hub::claude_api::UPSTREAM)),
        live: Live::new(),
        admin_origin: Some(origin.clone()),
        authz: Arc::new(authz),
    };
    let control = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let control_addr = control.local_addr().unwrap();
    let admin = saarthi_hub::admin::Admin::new(hub.clone(), &saarthi_hub::admin::origin(&origin).unwrap()).unwrap();
    tokio::spawn(saarthi_hub::serve(control, hub));
    tokio::spawn(saarthi_hub::admin::serve(admin_listener, admin, None));
    let mut c = ControlServiceClient::connect(format!("http://{control_addr}")).await.unwrap();
    let mut page = Page { http: reqwest::Client::new(), base: origin.clone(), origin: origin.clone(), cookie: None };

    // The page itself, with a policy that runs only its own script.
    let html = page.http.get(format!("{origin}/")).send().await.unwrap();
    assert!(html.headers()["content-security-policy"].to_str().unwrap().contains("script-src 'self'"));
    assert!(html.text().await.unwrap().contains("/app.js"));
    // A HEAD, such as `curl -I`, carries no Origin and changes nothing, as a GET.
    assert_eq!(page.http.head(format!("{origin}/")).send().await.unwrap().status(), StatusCode::OK);
    assert_eq!(page.get("/api/me").await.0, StatusCode::UNAUTHORIZED);

    // A link for the owner from a client of theirs; none for a person the hub does not know.
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner();
    let code = link.link.strip_prefix(&format!("{origin}/enrol#")).expect("a link to the page with the code after #").to_string();
    let stranger = c.enrol_admin(req(EnrolAdminRequest { person: "ana".into() })).await.unwrap_err();
    assert_eq!(stranger.code(), tonic::Code::NotFound);

    // Registering with it signs the owner in.
    let (status, start) = page.post("/api/enrol/start", json!({"code": code})).await;
    assert_eq!(status, StatusCode::OK, "{start}");
    let (mut phone, cred) = Authenticator::create(&start["options"], &origin);
    let (status, done) = page.post("/api/enrol/finish", json!({"ceremony": start["ceremony"], "credential": cred})).await;
    assert_eq!((status, done["person"].as_str()), (StatusCode::OK, Some("owner")), "{done}");
    let (status, me) = page.get("/api/me").await;
    assert_eq!((status, me["person"].as_str()), (StatusCode::OK, Some("owner")));
    assert_eq!(me["passkeys"].as_array().unwrap().len(), 1);
    assert_eq!(me["may"]["audit"], true);

    // The link is spent.
    let (status, _) = page.post("/api/enrol/start", json!({"code": code})).await;
    assert_eq!(status, StatusCode::GONE);

    // Signed out, then in again with the passkey alone.
    page.post("/api/signout", json!({})).await;
    assert_eq!(page.cookie, None);
    assert_eq!(page.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    // A tampered signature, or a passkey for this hub it never registered, signs no one in.
    let (_, start) = page.post("/api/signin/start", json!({})).await;
    let mut forged = phone.get(&start["options"], &origin);
    let mut sig = unb64(forged["response"]["signature"].as_str().unwrap());
    *sig.last_mut().unwrap() ^= 1;
    forged["response"]["signature"] = b64(&sig).into();
    let (status, _) = page.post("/api/signin/finish", json!({"ceremony": start["ceremony"], "credential": forged})).await;
    assert_eq!((status, page.cookie.is_none()), (StatusCode::BAD_REQUEST, true));
    let (_, start) = page.post("/api/signin/start", json!({})).await;
    let (mut other, _) = Authenticator::create(
        &json!({"publicKey": {"rp": {"id": "localhost"}, "user": {"id": b64(uuid::Uuid::new_v4().as_bytes())}, "challenge": "",
            "authenticatorSelection": {"residentKey": "required", "userVerification": "required"}}}),
        &origin,
    );
    let (status, _) = page.post("/api/signin/finish", json!({"ceremony": start["ceremony"], "credential": other.get(&start["options"], &origin)})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (_, start) = page.post("/api/signin/start", json!({})).await;
    let assertion = phone.get(&start["options"], &origin);
    let (status, done) = page.post("/api/signin/finish", json!({"ceremony": start["ceremony"], "credential": assertion})).await;
    assert_eq!((status, done["person"].as_str()), (StatusCode::OK, Some("owner")), "{done}");
    let (_, me) = page.get("/api/me").await;
    assert!(me["passkeys"][0]["last_used_ms"].as_i64().is_some());

    // A replayed assertion is not taken: its ceremony is gone.
    let (status, _) = page.post("/api/signin/finish", json!({"ceremony": start["ceremony"], "credential": assertion})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A call from another site's page is refused, and the last passkey stays.
    let cookie = page.cookie.clone().unwrap();
    let elsewhere = page
        .http
        .post(format!("{origin}/api/signout"))
        .header("origin", "https://elsewhere.example")
        .header("cookie", format!("saarthi_admin={cookie}"))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(elsewhere.status(), StatusCode::FORBIDDEN);
    let id = me["passkeys"][0]["id"].as_str().unwrap().to_string();
    let (status, _) = page.call(reqwest::Method::DELETE, &format!("/api/passkeys/{id}"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Who calls the hub: the client's two calls and the stream it now holds open, from
    // this machine; the nodes, which never called; the owner with one passkey.
    let watch = c.watch(req(WatchRequest::default())).await.unwrap().into_inner();
    let (status, seen) = page.get("/api/activity").await;
    assert_eq!(status, StatusCode::OK);
    let client = &seen["clients"][0];
    assert_eq!((client["name"].as_str(), client["last_call"].as_str()), (Some("test-client"), Some("Watch")));
    assert_eq!((client["address"].as_str(), client["open"].as_i64()), (Some("127.0.0.1"), Some(1)));
    let calls = client["calls"].as_array().unwrap();
    assert_eq!((calls.len(), calls.iter().map(|n| n.as_i64().unwrap()).sum::<i64>()), (168, 3));
    let nodes: Vec<(&str, i64, bool)> = seen["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["name"].as_str().unwrap(), n["last_ms"].as_i64().unwrap(), n["connected"].as_bool().unwrap()))
        .collect();
    assert_eq!(nodes, [("app-node", 0, false), ("other-node", 0, false), ("test-node", 0, false)]);
    assert_eq!((seen["people"][0]["person"].as_str(), seen["people"][0]["passkeys"].as_i64()), (Some("owner"), Some(1)));
    // The stream closed, nothing is open.
    drop(watch);
    let mut open = 1;
    for _ in 0..50 {
        open = page.get("/api/activity").await.1["clients"][0]["open"].as_i64().unwrap();
        if open == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(open, 0);

    // The refusals are the owner's to read until a policy says otherwise, which holds for
    // the page as for any client.
    let (status, list) = page.get("/api/refusals").await;
    assert_eq!(status, StatusCode::OK);
    assert!(list["refusals"].as_array().unwrap().is_empty());
    let forbid = r#"forbid (principal == Saarthi::Person::"owner", action == Saarthi::Action::"ViewAudit", resource);"#;
    c.set_policy(req(SetPolicyRequest { id: "no-audit-on-the-page".into(), text: forbid.into() })).await.unwrap();
    let (_, me) = page.get("/api/me").await;
    assert_eq!(me["may"]["audit"], false);
    let (status, refused) = page.get("/api/refusals").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["error"], "not allowed: ViewAudit on this hub");
    assert_eq!(page.get("/api/activity").await.0, StatusCode::FORBIDDEN);
}
