//! The hub's admin page (phase PHS-20261126-f3e51h item 18, ADR-0082), end to end on
//! loopback: an enrolment link from the control service, a passkey registered with it by a
//! software authenticator holding a discoverable P-256 credential as a phone's or a Mac's
//! passkey provider does, signing in with it without a name, and the page's calls held to
//! the policies as the person signed in.

mod common;

use common::req;
use openssl::bn::{BigNum, BigNumContext};
use openssl::ec::{EcGroup, EcKey};
use openssl::ecdsa::EcdsaSig;
use openssl::nid::Nid;
use openssl::pkey::Private;
use reqwest::StatusCode;
use saarthi_hub::accounts::Accounts;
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
        assert_eq!(
            pk["authenticatorSelection"]["residentKey"], "required",
            "sign-in without a name needs a discoverable credential"
        );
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
            head(0, 1),
            head(0, 2),
            head(0, 3),
            neg(-7),
            neg(-1),
            head(0, 1),
            neg(-2),
            bstr(&x.to_vec_padded(32).unwrap()),
            neg(-3),
            bstr(&y.to_vec_padded(32).unwrap()),
        ]
        .concat();
        let auth_data =
            [a.auth_data(0x40 | UP_UV), vec![0; 16], (a.id.len() as u16).to_be_bytes().to_vec(), a.id.clone(), cose]
                .concat();
        let attestation =
            [head(5, 3), tstr("fmt"), tstr("none"), tstr("attStmt"), head(5, 0), tstr("authData"), bstr(&auth_data)]
                .concat();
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
        assert!(
            pk["allowCredentials"].as_array().is_none_or(|a| a.is_empty()),
            "a sign-in by passkey names no credentials"
        );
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

/// A hub with its admin page on loopback, the token files loaded as at start; `key`, a
/// secrets key, lets it keep Claude tokens added from the page.
struct Setup {
    dir: tempfile::TempDir,
    hub: Hub,
    origin: String,
    c: ControlServiceClient<tonic::transport::Channel>,
    page: Page,
}

async fn setup(key: Option<&str>) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let admin_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://localhost:{}", admin_listener.local_addr().unwrap().port());
    let url = saarthi_hub::admin::origin(&origin).unwrap();
    let hub = Hub::build(saarthi_hub::config::Config {
        secrets_key: key.map(|k| saarthi_hub::people::SecretsKey::parse(k).unwrap()),
        admin_origin: Some(url.clone()),
        ..common::config(&dir.path().join("hub.db"))
    })
    .await
    .unwrap();
    let control = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let control_addr = control.local_addr().unwrap();
    let admin = saarthi_hub::admin::Admin::new(hub.clone(), &url).unwrap();
    tokio::spawn(saarthi_hub::serve(control, hub.clone()));
    tokio::spawn(saarthi_hub::admin::serve(admin_listener, admin, None));
    let c = ControlServiceClient::connect(format!("http://{control_addr}")).await.unwrap();
    let page = Page { http: reqwest::Client::new(), base: origin.clone(), origin: origin.clone(), cookie: None };
    Setup { dir, hub, origin, c, page }
}

/// The token of an account at Anthropic.
fn token(accounts: &saarthi_hub::accounts::Accounts, name: &str) -> Option<String> {
    match accounts.credential(name, &Default::default())? {
        saarthi_hub::accounts::Credential::Anthropic { token } => Some(token),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_enrolled_from_a_one_time_link_signs_the_owner_in_and_the_page_is_held_to_the_policies() {
    let Setup { dir: _dir, hub, origin, mut c, mut page } = setup(None).await;

    // The page itself, with a policy that runs only its own script.
    let html = page.http.get(format!("{origin}/")).send().await.unwrap();
    assert!(html.headers()["content-security-policy"].to_str().unwrap().contains("script-src 'self'"));
    let html = html.text().await.unwrap();
    assert!(html.contains("/app.js"));
    // Nothing inline, which that policy would refuse without a word, and every file it asks for is served.
    assert!(!html.contains("<style") && !html.contains(" style=") && !html.contains("<script>"));
    let css = page.http.get(format!("{origin}/app.css")).send().await.unwrap().text().await.unwrap();
    let asked = |text: &str, mark: &str| -> Vec<String> {
        text.split(mark).skip(1).map(|t| t.split(['\'', '"']).next().unwrap().to_string()).collect()
    };
    let files = [asked(&html, "src=\""), asked(&html, "<link rel=\"icon\" href=\""), asked(&css, "url('")].concat();
    assert!(files.len() > 10, "{files:?}");
    for file in files {
        let r = page.http.get(format!("{origin}{file}")).send().await.unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{file}");
        assert_ne!(r.headers()["content-type"], "application/octet-stream", "{file}");
    }
    // A HEAD, such as `curl -I`, carries no Origin and changes nothing, as a GET.
    assert_eq!(page.http.head(format!("{origin}/")).send().await.unwrap().status(), StatusCode::OK);
    assert_eq!(page.get("/api/me").await.0, StatusCode::UNAUTHORIZED);

    // A link for the owner from a client of theirs; none for a person the hub does not know.
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner();
    let code = link
        .link
        .strip_prefix(&format!("{origin}/enrol#"))
        .expect("a link to the page with the code after #")
        .to_string();
    let stranger = c.enrol_admin(req(EnrolAdminRequest { person: "ana".into() })).await.unwrap_err();
    assert_eq!(stranger.code(), tonic::Code::NotFound);

    // It says for whom it is and at which hub, and is as good after that; another says nothing.
    for _ in 0..2 {
        let (status, whom) = page.post("/api/enrol/whom", json!({"code": code})).await;
        assert_eq!((status, whom["person"].as_str(), whom["hub"].is_string()), (StatusCode::OK, Some("owner"), true));
    }
    assert_eq!(page.post("/api/enrol/whom", json!({"code": "x"})).await.0, StatusCode::GONE);

    // Registering with it signs the owner in.
    let (status, start) = page.post("/api/enrol/start", json!({"code": code})).await;
    assert_eq!(status, StatusCode::OK, "{start}");
    let (mut phone, cred) = Authenticator::create(&start["options"], &origin);
    let (status, done) =
        page.post("/api/enrol/finish", json!({"ceremony": start["ceremony"], "credential": cred})).await;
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
    let (status, _) =
        page.post("/api/signin/finish", json!({"ceremony": start["ceremony"], "credential": forged})).await;
    assert_eq!((status, page.cookie.is_none()), (StatusCode::BAD_REQUEST, true));
    let (_, start) = page.post("/api/signin/start", json!({})).await;
    let (mut other, _) = Authenticator::create(
        &json!({"publicKey": {"rp": {"id": "localhost"}, "user": {"id": b64(uuid::Uuid::new_v4().as_bytes())}, "challenge": "",
            "authenticatorSelection": {"residentKey": "required", "userVerification": "required"}}}),
        &origin,
    );
    let (status, _) = page
        .post(
            "/api/signin/finish",
            json!({"ceremony": start["ceremony"], "credential": other.get(&start["options"], &origin)}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (_, start) = page.post("/api/signin/start", json!({})).await;
    let assertion = phone.get(&start["options"], &origin);
    let (status, done) =
        page.post("/api/signin/finish", json!({"ceremony": start["ceremony"], "credential": assertion})).await;
    assert_eq!((status, done["person"].as_str()), (StatusCode::OK, Some("owner")), "{done}");
    let (_, me) = page.get("/api/me").await;
    assert!(me["passkeys"][0]["last_used_ms"].as_i64().is_some());

    // A replayed assertion is not taken: its ceremony is gone.
    let (status, _) =
        page.post("/api/signin/finish", json!({"ceremony": start["ceremony"], "credential": assertion})).await;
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
    // A machine the hub knows comes with its last hour's load in per cent, for one who may read its health.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let (id, _) = hub.db.register_node("test-node", "0.0.0", now).await.unwrap();
    let metric = |name: &str, value: f64| saarthi_proto::event::v1::Metric { name: name.into(), value };
    let samples = [
        (now - 2 * 3_600_000, vec![metric("cpu.util_pct", 99.0)]),
        (
            now - 60_000,
            vec![metric("cpu.util_pct", 41.26), metric("mem.used_bytes", 1.0), metric("mem.total_bytes", 4.0)],
        ),
        (now - 1_000, vec![metric("node.keep_awake", 1.0)]),
    ];
    for (time_ms, metrics) in samples {
        hub.db.store_health(&id, &saarthi_proto::event::v1::HealthSample { time_ms, metrics }).await.unwrap();
    }
    let (_, seen) = page.get("/api/activity").await;
    assert_eq!(seen["nodes"][2]["load"], json!({"cpu": [41.3], "mem": [25.0], "disk": []}));
    assert_eq!(seen["nodes"][0]["load"], json!({"cpu": [], "mem": [], "disk": []}));
    assert_eq!(seen["known"], json!(["test-node"]));
    assert_eq!(
        (seen["people"][0]["person"].as_str(), seen["people"][0]["passkeys"].as_i64()),
        (Some("owner"), Some(1))
    );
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

/// Registers a passkey on `page` from an enrolment link, which signs it in.
async fn enrol_with(page: &mut Page, link: &str, origin: &str) -> Authenticator {
    let code = link.strip_prefix(&format!("{origin}/enrol#")).expect("a link to the page");
    let (status, start) = page.post("/api/enrol/start", json!({"code": code})).await;
    assert_eq!(status, StatusCode::OK, "{start}");
    let (key, cred) = Authenticator::create(&start["options"], origin);
    let (status, done) =
        page.post("/api/enrol/finish", json!({"ceremony": start["ceremony"], "credential": cred})).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    key
}

fn as_token<T>(body: T, token: &str) -> tonic::Request<T> {
    let mut r = tonic::Request::new(body);
    r.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    r
}

const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[tokio::test(flavor = "multi_thread")]
async fn people_onboarded_hold_their_own_tokens_and_offboarding_takes_everything_back() {
    let Setup { dir, hub, origin, mut c, page: mut owner } = setup(Some(KEY)).await;
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner().link;
    enrol_with(&mut owner, &link, &origin).await;

    // Ana is onboarded as a member, with a link for her first passkey; a name twice or a
    // role the hub lacks is refused.
    let (status, made) = owner.post("/api/people", json!({"name": "ana", "role": "member"})).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    assert_eq!(owner.post("/api/people", json!({"name": "ana", "role": "member"})).await.0, StatusCode::CONFLICT);
    assert_eq!(owner.post("/api/people", json!({"name": "bo", "role": "king"})).await.0, StatusCode::BAD_REQUEST);
    let mut ana = Page { http: reqwest::Client::new(), base: origin.clone(), origin: origin.clone(), cookie: None };
    enrol_with(&mut ana, made["link"].as_str().unwrap(), &origin).await;
    let (_, me) = ana.get("/api/me").await;
    assert_eq!(me["person"], "ana");
    assert_eq!(
        (me["may"]["people"].as_bool(), me["may"]["tokens"].as_bool(), me["may"]["own_clients"].as_bool()),
        (Some(false), Some(false), Some(true))
    );

    // She adds a client of her own, shown once; not one of the owner's, and no node.
    let (status, phone) =
        ana.post("/api/tokens", json!({"kind": "client", "name": "ana-phone", "person": "ana"})).await;
    assert_eq!(status, StatusCode::OK, "{phone}");
    let phone_token = phone["token"].as_str().unwrap().to_string();
    assert!(phone_token.starts_with("sc_"));
    assert_eq!(
        ana.post("/api/tokens", json!({"kind": "client", "name": "x", "person": "owner"})).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        ana.post("/api/tokens", json!({"kind": "node", "name": "ana-mac", "person": "ana"})).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        ana.post("/api/tokens", json!({"kind": "client", "name": "ana-phone", "person": "ana"})).await.0,
        StatusCode::CONFLICT
    );
    // She sees herself and her own tokens; the owner sees everyone's, the files' lines as such.
    let (_, hers) = ana.get("/api/people").await;
    assert_eq!(hers["people"].as_array().unwrap().len(), 1);
    assert!(hers["tokens"].as_array().unwrap().iter().all(|t| t["person"] == "ana"));
    let (_, all) = owner.get("/api/people").await;
    let listed = |name: &str| all["tokens"].as_array().unwrap().iter().find(|t| t["name"] == name).cloned().unwrap();
    assert_eq!(
        (listed("test-client")["bootstrap"].as_bool(), listed("ana-phone")["bootstrap"].as_bool()),
        (Some(true), Some(false))
    );
    assert!(!all.to_string().contains(&phone_token));

    // What a client is: said when it is added or later, one of four words, and by who may change the token.
    let id = |all: &Value, name: &str| {
        let all = all["tokens"].as_array().unwrap();
        all.iter().find(|t| t["name"] == name && t["revoked_ms"].is_null()).unwrap()["id"].as_str().unwrap().to_string()
    };
    let put = reqwest::Method::PUT;
    let (hers, files) = (
        format!("/api/tokens/{}/device", id(&all, "ana-phone")),
        format!("/api/tokens/{}/device", id(&all, "test-client")),
    );
    assert_eq!(listed("ana-phone")["device"], "");
    assert_eq!(ana.call(put.clone(), &hers, Some(json!({"device": "phone"}))).await.0, StatusCode::OK);
    assert_eq!(ana.call(put.clone(), &hers, Some(json!({"device": "fridge"}))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(ana.call(put.clone(), &files, Some(json!({"device": "phone"}))).await.0, StatusCode::FORBIDDEN);
    assert_eq!(owner.call(put, &files, Some(json!({"device": "terminal"}))).await.0, StatusCode::OK);
    let bot = json!({"kind": "client", "name": "bot", "person": "owner", "device": "app"});
    let (_, bot) = owner.post("/api/tokens", bot).await;
    owner.post(&format!("/api/tokens/{}/rotate", bot["id"].as_str().unwrap()), json!({})).await;
    let (_, all) = owner.get("/api/people").await;
    let device = |name: &str| {
        let all = all["tokens"].as_array().unwrap();
        all.iter().find(|t| t["name"] == name && t["revoked_ms"].is_null()).unwrap()["device"].clone()
    };
    assert_eq!(
        (device("ana-phone"), device("test-client"), device("bot")),
        (json!("phone"), json!("terminal"), json!("app"))
    );

    // Her token calls as her, and holds a watch open.
    c.list_nodes(as_token(ListNodesRequest::default(), &phone_token)).await.unwrap();
    let mut watch = c.watch(as_token(WatchRequest::default(), &phone_token)).await.unwrap().into_inner();

    // A node token for her from the owner, rotated: the old one stops, the new one is hers.
    let (_, mac) = owner.post("/api/tokens", json!({"kind": "node", "name": "ana-mac", "person": "ana"})).await;
    let (status, rotated) = owner.post(&format!("/api/tokens/{}/rotate", mac["id"].as_str().unwrap()), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{rotated}");
    let new_mac = rotated["token"].as_str().unwrap();
    assert_eq!(hub.node_tokens.name_for(&format!("Bearer {}", mac["token"].as_str().unwrap())), None);
    assert_eq!(
        hub.node_tokens.holder(&format!("Bearer {new_mac}")).map(|h| (h.name, h.person)),
        Some(("ana-mac".into(), "ana".into()))
    );
    // A token file's line, revoked from the page, stops.
    let file_node = all["tokens"].as_array().unwrap().iter().find(|t| t["name"] == "other-node").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(owner.post(&format!("/api/tokens/{file_node}/revoke"), json!({})).await.0, StatusCode::OK);
    assert_eq!(hub.node_tokens.name_for("Bearer t-node-2"), None);

    // Claude accounts: kept sealed under the key, relayed, and stopped.
    let (status, added) =
        owner.post("/api/accounts", json!({"name": "team", "token": "sk-ant-oat01-team", "person": "ana"})).await;
    assert_eq!(status, StatusCode::OK, "{added}");
    // What is plainly another provider's key is not sent to Anthropic, and the refusal does not repeat it.
    for (key, whose) in
        [("sk-proj-0123456789", "OpenAI"), ("AIza0123456789", "Google"), ("sk-or-v1-0123", "OpenRouter")]
    {
        let (status, why) = owner.post("/api/accounts", json!({"name": "other", "token": key, "person": "ana"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{why}");
        assert!(why.to_string().contains(&format!("a key of {whose}'s")) && !why.to_string().contains("0123"), "{why}");
        assert!(!hub.accounts.has("other"));
    }
    owner.post("/api/accounts", json!({"name": "kept", "token": "sk-ant-oat01-kept", "person": "owner"})).await;
    assert_eq!(token(&hub.accounts, "team").as_deref(), Some("sk-ant-oat01-team"));
    let file = sqlx::SqlitePool::connect(&format!("sqlite://{}", dir.path().join("hub.db").display())).await.unwrap();
    let sealed: Vec<u8> =
        sqlx::query_scalar("SELECT sealed FROM accounts WHERE name = 'team'").fetch_one(&file).await.unwrap();
    assert!(!sealed.windows(6).any(|w| w == b"sk-ant"));

    // Numbers: the owner's are of everything, hers of her own sessions, accounts and machines.
    let now = saarthi_hub::node_service::now_ms();
    let (hers_node, _) = hub.db.register_node("ana-mac", "0.1.0", now).await.unwrap();
    let (his_node, _) = hub.db.register_node("test-node", "0.1.0", now).await.unwrap();
    hub.authz.name_node(&hers_node, "ana-mac");
    for (node, id, by, account, tokens) in [
        (&hers_node, "s_hers", "client:ana-phone", "team", 1_000_000),
        (&his_node, "s_his", "client:test-client", "kept", 2_000_000),
    ] {
        let s = saarthi_proto::event::v1::Session {
            id: id.into(),
            launched_by: by.into(),
            started_ms: now - 5000,
            account: account.into(),
            ..Default::default()
        };
        hub.db.store_session(node, &s).await.unwrap();
        let launched = "UPDATE sessions SET launched_by = ?2 WHERE id = ?1";
        sqlx::query(launched).bind(id).bind(by).execute(&file).await.unwrap();
        hub.authz.set_session(node, &s).unwrap();
        hub.authz.set_node(node, &[]).unwrap();
        sqlx::query(
            "INSERT INTO usage_messages (node_id, session_id, message_id, seq, time_ms, model, effort, agent, input, output,
               cache_read, cache_write, tool_uses, account) VALUES (?1, ?2, ?2, 1, ?3, 'claude-haiku-5-5', '', '', 0, ?4, 0, 0, 0, ?5)",
        )
        .bind(node)
        .bind(id)
        .bind(now - 1000)
        .bind(tokens)
        .bind(account)
        .execute(&file)
        .await
        .unwrap();
        let metrics = [("cpu.util_pct", 40.0), ("mem.used_bytes", 5.0), ("mem.total_bytes", 10.0)];
        let metrics =
            metrics.map(|(name, value)| saarthi_proto::event::v1::Metric { name: name.into(), value }).to_vec();
        let sample = saarthi_proto::event::v1::HealthSample { time_ms: now - 1000, metrics };
        hub.db.store_health(node, &sample).await.unwrap();
    }
    let names = |v: &Value| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let (_, hers) = ana.get("/api/used").await;
    let (_, all) = owner.get("/api/used").await;
    assert_eq!(
        (names(&hers["used"]["account"]), names(&hers["used"]["client"])),
        (vec!["team".into()], vec!["ana-phone".into()])
    );
    assert_eq!(names(&hers["used"]["person"]), ["ana"]);
    assert_eq!(names(&all["used"]["person"]), ["ana", "owner"]);
    assert_eq!(
        (hers["used"]["all"][""]["week"]["cost"].as_f64(), all["used"]["all"][""]["month"]["cost"].as_f64()),
        (Some(0.5), Some(1.5))
    );
    let (_, hers) = ana.get("/api/now").await;
    let (_, all) = owner.get("/api/now").await;
    assert_eq!(hers["linked"], json!([]), "none of hers, though others' may be");
    assert_eq!(
        (names(&hers["accounts"]), hers["running"]["node"].clone()),
        (vec!["team".into()], json!({"ana-mac": 1}))
    );
    assert_eq!(
        (names(&all["accounts"]).len() >= 2, all["running"]["person"].clone()),
        (true, json!({"ana": 1, "owner": 1}))
    );
    // Quotas on an account: an admin's to set and its owner's, on the page of whoever sees the account, and of nobody else.
    let set = |account: &str, of: Value| {
        let mut q = json!({"account": account, "period": "month", "most": 2e6, "zone": "Asia/Kolkata", "warns": true});
        q.as_object_mut().unwrap().extend(of.as_object().unwrap().clone());
        q
    };
    let (status, quota) = owner.post("/api/quotas", set("team", json!({"label": "project", "value": "demo"}))).await;
    assert_eq!((status, quota["used"].as_f64(), quota["value"].as_str()), (StatusCode::OK, Some(0.0), Some("demo")));
    let others = names(&all["accounts"]).into_iter().find(|n| n != "team").unwrap();
    let (status, hidden) = owner.post("/api/quotas", set(&others, json!({"client": "test-client"}))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, no) = owner.post("/api/quotas", set("team", json!({"client": "x", "period": "decade"}))).await;
    assert_eq!((status, no["error"].as_str()), (StatusCode::BAD_REQUEST, Some("a quota has a period")));
    let (_, now) = ana.get("/api/now").await;
    assert_eq!((now["quotas"].as_array().unwrap(), now["windows"].clone()), (&vec![quota.clone()], json!([])));
    assert_eq!(now["accounts"]["team"]["may_set_quotas"], true);
    let (_, now) = owner.get("/api/now").await;
    assert_eq!(
        (now["quotas"].as_array().unwrap().len(), &now["accounts"]["team"]["may_set_quotas"]),
        (2, &json!(true))
    );
    let id = quota["id"].as_str().unwrap();
    let hers = set("team", json!({"id": id, "label": "project", "value": "demo", "most": 9e9}));
    assert_eq!(ana.post("/api/quotas", hers).await.0, StatusCode::OK);
    // On one that is only shared with her she sets and removes none, and hears of none but her own.
    let share = format!("/api/accounts/{others}/share");
    let with_ana = |ends: bool| json!({"person": "ana", "ends": ends});
    assert_eq!(owner.post(&share, with_ana(false)).await.0, StatusCode::OK);
    let (_, of_ana) = owner.post("/api/quotas", set(&others, json!({"person": "ana"}))).await;
    let (_, now) = ana.get("/api/now").await;
    let seen = now["quotas"].as_array().unwrap().iter().filter(|q| q["account"] == *others);
    assert_eq!(seen.map(|q| q["person"].as_str().unwrap()).collect::<Vec<_>>(), ["ana"]);
    let stands = |now: &Value| {
        let a = &now["accounts"][&others];
        ["may_set_quotas", "may_share", "shared"].map(|k| a[k].as_bool().unwrap())
    };
    assert_eq!((stands(&now), &now["accounts"][&others]["under"]), ([false, false, true], &json!({})));
    let (_, now) = owner.get("/api/now").await;
    assert_eq!(stands(&now), [true, true, false]);
    let (_, held) = owner.get("/api/people").await;
    let shared = |of: &Value| {
        of["accounts"].as_array().unwrap().iter().find(|a| a["name"] == *others).unwrap()["shared_with"].clone()
    };
    assert_eq!(shared(&held), json!(["ana"]));
    let (_, held) = ana.get("/api/people").await;
    assert_eq!(shared(&held), json!([]));
    // Her own she shares and limits like an admin theirs.
    let hers = "/api/accounts/team/share";
    assert_eq!(ana.post(hers, json!({"person": "nobody"})).await.0, StatusCode::NOT_FOUND);
    let (status, limit) = ana.post("/api/quotas", set("team", json!({"person": "owner"}))).await;
    assert_eq!((status, &limit["person"]), (StatusCode::OK, &json!("owner")));
    assert_eq!(ana.post(hers, json!({"person": "owner"})).await.0, StatusCode::OK);
    assert_eq!(ana.post(hers, json!({"person": "owner", "ends": true})).await.0, StatusCode::OK);
    let limit = format!("/api/quotas/{}", limit["id"].as_str().unwrap());
    let gone = ana.call(reqwest::Method::DELETE, &limit, None).await.0;
    assert_eq!(gone, StatusCode::NOT_FOUND, "it went with the sharing");
    let of = |q: &Value| format!("/api/quotas/{}", q["id"].as_str().unwrap());
    let more = set(&others, json!({"id": of_ana["id"], "person": "ana", "most": 9e9}));
    assert_eq!(ana.post("/api/quotas", more).await.0, StatusCode::FORBIDDEN);
    assert_eq!(ana.call(reqwest::Method::DELETE, &of(&of_ana), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(ana.call(reqwest::Method::DELETE, &of(&hidden), None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(owner.call(reqwest::Method::DELETE, &of(&of_ana), None).await.0, StatusCode::OK);
    assert_eq!(owner.post(&share, with_ana(true)).await.0, StatusCode::OK);
    let take = format!("/api/quotas/{id}");
    assert_eq!(owner.call(reqwest::Method::DELETE, &take, None).await.0, StatusCode::OK);
    assert_eq!(owner.call(reqwest::Method::DELETE, &take, None).await.0, StatusCode::NOT_FOUND);
    for (session, project) in [("s_hers", "ana-p"), ("s_his", "his-p")] {
        let labels = "UPDATE sessions SET labels = json_object('project', ?2) WHERE id = ?1";
        sqlx::query(labels).bind(session).bind(project).execute(&file).await.unwrap();
    }
    let (_, theirs) = ana.get("/api/projects").await;
    assert_eq!(theirs, json!({"projects": ["ana-p"]}));
    let (status, day) = ana.get("/api/nodes/ana-mac/day").await;
    assert_eq!((status, day["last"]["cpu.util_pct"].as_f64()), (StatusCode::OK, Some(40.0)), "{day}");
    assert_eq!(day["mem"].as_array().map(|m| (m.len(), m[95].as_f64())), Some((96, Some(50.0))));
    assert_eq!(ana.get("/api/nodes/test-node/day").await.0, StatusCode::NOT_FOUND);
    assert_eq!(owner.get("/api/nodes/test-node/day").await.0, StatusCode::OK);
    let (_, held) = ana.get("/api/people").await;
    assert_eq!(
        held["accounts"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect::<Vec<_>>(),
        ["team"]
    );

    // Ana offboarded: her watch closes, her token fails, her sign-in ends, her account stops.
    // The owner is not offboarded, by anyone.
    assert_eq!(owner.post("/api/people/owner/offboard", json!({})).await.0, StatusCode::CONFLICT);
    assert_eq!(owner.post("/api/people/ana/offboard", json!({})).await.0, StatusCode::OK);
    let closed = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            match watch.message().await {
                Ok(Some(_)) => continue,
                other => return other,
            }
        }
    })
    .await
    .expect("the watch closes");
    assert!(closed.is_err() || matches!(closed, Ok(None)), "{closed:?}");
    let refused = c.list_nodes(as_token(ListNodesRequest::default(), &phone_token)).await.unwrap_err();
    assert_eq!(refused.code(), tonic::Code::Unauthenticated);
    assert_eq!(ana.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(hub.node_tokens.name_for(&format!("Bearer {new_mac}")), None);
    assert!(!hub.accounts.has("team"));
    assert!(!hub.authz.is_person("ana"));

    // After a restart: the revoked file line stays revoked, the page's tokens and the kept
    // account come back under the key, and nothing of Ana's does.
    use saarthi_hub::people::{Kind, SecretsKey, load_tokens};
    let nodes = Tokens::parse(common::TOKENS).unwrap();
    load_tokens(&hub.db, Kind::Node, &nodes, &hub.authz).await.unwrap();
    assert_eq!(
        (nodes.name_for("Bearer t-node-2"), nodes.name_for("Bearer t-node").as_deref()),
        (None, Some("test-node"))
    );
    assert_eq!(nodes.name_for(&format!("Bearer {new_mac}")), None);
    let claude = Accounts::parse("").unwrap();
    claude.load(&hub.db, Some(&SecretsKey::parse(KEY).unwrap()), &hub.authz, &hub.servers).await.unwrap();
    assert_eq!(claude.names(), ["kept"]);
    assert_eq!(token(&claude, "kept").as_deref(), Some("sk-ant-oat01-kept"));
    // Under another key it does not open, and is left out.
    let other = Accounts::parse("").unwrap();
    other
        .load(&hub.db, Some(&SecretsKey::parse(&KEY.replace('0', "f")).unwrap()), &hub.authz, &hub.servers)
        .await
        .unwrap();
    assert!(other.names().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn policies_are_checked_tried_and_saved_from_the_page_and_apply_to_clients_at_once() {
    let Setup { dir: _dir, hub: _, origin, mut c, page: mut owner } = setup(None).await;
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner().link;
    enrol_with(&mut owner, &link, &origin).await;

    let (status, p) = owner.get("/api/policies").await;
    assert_eq!(status, StatusCode::OK, "{p}");
    assert_eq!((p["bootstrap_source"].as_str(), p["may_edit"].as_bool()), (Some("built in"), Some(true)));
    assert!(p["bootstrap"].as_str().unwrap().contains("@id(\"admin\")"));
    assert!(p["actions"].as_array().unwrap().iter().any(|a| a == "ManagePolicies"));
    assert!(p["entities"]["Client"].as_array().unwrap().iter().any(|c| c == "test-client"));

    // A draft that does not fit the schema is said so; one that does, fits.
    let (_, bad) = owner
        .post(
            "/api/policies/check",
            json!({"id": "bad", "text": "permit (principal, action, resource) when { resource.nope };"}),
        )
        .await;
    assert_eq!(bad["fits"], false);
    assert!(bad["error"].as_str().unwrap().contains("policy bad"));
    let forbid = r#"@id("no-policy-changes") forbid (principal == Saarthi::Client::"test-client", action == Saarthi::Action::"ManagePolicies", resource);"#;
    let (_, fits) = owner.post("/api/policies/check", json!({"id": "lock", "text": forbid})).await;
    assert_eq!(fits["fits"], true);

    // Tried: allowed now by the bootstrap's admin policy, refused with the draft by it.
    let ask = |draft: Value| json!({"principal": {"type": "Client", "id": "test-client"}, "action": "ManagePolicies", "resource": {"type": "Hub", "id": "hub"}, "draft": draft});
    let (status, tried) = owner.post("/api/policies/try", ask(json!({"id": "lock", "text": forbid}))).await;
    assert_eq!(status, StatusCode::OK, "{tried}");
    assert_eq!(tried["now"]["allowed"], true);
    assert_eq!(tried["now"]["reasons"], json!([{"part": "bootstrap", "policy": "admin"}]));
    assert_eq!(tried["draft"]["allowed"], false);
    assert_eq!(tried["draft"]["reasons"], json!([{"part": "lock", "policy": "no-policy-changes"}]));
    // Trying saved nothing: the client still changes policies.
    c.set_policy(req(SetPolicyRequest { id: "harmless".into(), text: "".into() })).await.unwrap();
    // A request that does not fit the schema is refused with the reason.
    let (status, wrong) = owner.post("/api/policies/try", json!({"principal": {"type": "Client", "id": "test-client"}, "action": "Kill", "resource": {"type": "Hub", "id": "hub"}})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");

    // Saved, it applies to the client at once; deleted, it no longer does.
    let (status, saved) = owner.call(reqwest::Method::PUT, "/api/policies/lock", Some(json!({"text": forbid}))).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let refused = c.set_policy(req(SetPolicyRequest { id: "harmless".into(), text: "".into() })).await.unwrap_err();
    assert_eq!(refused.code(), tonic::Code::PermissionDenied);
    let (_, p) = owner.get("/api/policies").await;
    let lock = p["stored"].as_array().unwrap().iter().find(|s| s["id"] == "lock").unwrap().clone();
    assert_eq!(lock["updated_by"], "Saarthi::Person::\"owner\"");
    assert_eq!(
        owner
            .call(
                reqwest::Method::PUT,
                "/api/policies/bad",
                Some(json!({"text": "permit (principal, action, resource) when { resource.nope };"}))
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(owner.call(reqwest::Method::DELETE, "/api/policies/lock", None).await.0, StatusCode::OK);
    c.set_policy(req(SetPolicyRequest { id: "harmless".into(), text: "".into() })).await.unwrap();
    assert_eq!(owner.call(reqwest::Method::DELETE, "/api/policies/lock", None).await.0, StatusCode::NOT_FOUND);

    // A member neither sees nor changes them.
    let (_, made) = owner.post("/api/people", json!({"name": "ana", "role": "member"})).await;
    let mut ana = Page { http: reqwest::Client::new(), base: origin.clone(), origin: origin.clone(), cookie: None };
    enrol_with(&mut ana, made["link"].as_str().unwrap(), &origin).await;
    assert_eq!(ana.get("/api/policies").await.0, StatusCode::FORBIDDEN);
    assert_eq!(ana.post("/api/policies/try", ask(Value::Null)).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        ana.call(reqwest::Method::PUT, "/api/policies/x", Some(json!({"text": ""}))).await.0,
        StatusCode::FORBIDDEN
    );
}

/// A page that is closed at any moment leaves no policy in force that the record does not have, nor the other way round.
#[tokio::test(flavor = "multi_thread")]
async fn a_policy_saved_from_a_page_that_is_closed_is_there_and_in_force_or_neither() {
    let Setup { dir: _dir, hub: _, origin, mut c, page: mut owner } = setup(None).await;
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner().link;
    enrol_with(&mut owner, &link, &origin).await;
    let forbid =
        r#"forbid (principal == Saarthi::Client::"test-client", action == Saarthi::Action::"ViewAudit", resource);"#;
    let ask = json!({"principal": {"type": "Client", "id": "test-client"}, "action": "ViewAudit", "resource": {"type": "Hub", "id": "hub"}});
    let mut apart = 0;
    for n in 0..60 {
        let save = async {
            match n % 2 {
                0 => owner.call(reqwest::Method::PUT, "/api/policies/lock", Some(json!({"text": forbid}))).await,
                _ => owner.call(reqwest::Method::DELETE, "/api/policies/lock", None).await,
            }
        };
        let _ = tokio::time::timeout(std::time::Duration::from_micros(n * 7919 % 6000), save).await;
        // What was cut goes on for as long as the machine takes for it: only where the two stay apart is one half done.
        for look in 0.. {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            let stored = owner.get("/api/policies").await.1["stored"].as_array().unwrap().len() == 1;
            let allowed = owner.post("/api/policies/try", ask.clone()).await.1["now"]["allowed"].as_bool().unwrap();
            if stored != allowed || look == 100 {
                apart += u32::from(stored == allowed);
                break;
            }
        }
    }
    assert_eq!(apart, 0, "of 60");
}

/// Two change who may what at the same moment, as two admins would, or one whose first call was cut and goes on: what
/// the record says afterwards is what the hub holds itself to.
#[tokio::test(flavor = "multi_thread")]
async fn two_changes_of_who_may_what_at_once_leave_the_record_and_the_rule_as_one() {
    use saarthi_hub::people::{self, Kind};
    let Setup { dir: _dir, hub, c, .. } = setup(Some(KEY)).await;
    let mut wrong: std::collections::BTreeMap<&str, u32> = Default::default();
    let audit = |hub: &Hub| hub.authz.stored().iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
    for n in 0..100 {
        let ana = format!("ana{n}");
        people::onboard(&hub, &ana, "member", "x").await.unwrap();
        let name = format!("c{n}");
        let secret = format!("sk-{n}");
        let later = |k: u64| tokio::time::sleep(std::time::Duration::from_micros((n * 7919 + k * 104_729) % 700));
        let (token, _, _) = tokio::join!(
            async {
                later(1).await;
                people::add_token(&hub, Kind::Client, &name, &ana, "", "", "x").await
            },
            async {
                later(2).await;
                saarthi_hub::accounts::add(&hub, &name, "", &secret, &ana, "x").await
            },
            async {
                later(3).await;
                people::offboard(&hub, &ana, "x").await.unwrap()
            },
        );
        let let_in = token.is_ok_and(|(_, t)| hub.client_tokens.name_for(&format!("Bearer {t}")).is_some());
        *wrong.entry("a token of somebody offboarded is let in").or_default() += u32::from(let_in);
        let relayed = hub.accounts.has(&name);
        *wrong.entry("an account of somebody offboarded is relayed").or_default() += u32::from(relayed);

        // One token in place of another, twice at once.
        let (id, _) = people::add_token(&hub, Kind::Client, &format!("r{n}"), "owner", "", "", "x").await.unwrap();
        let _ = tokio::join!(people::rotate_token(&hub, &id, "x"), people::rotate_token(&hub, &id, "x"));
        let live = people::credentials(&hub).await.unwrap();
        let live = live.iter().filter(|c| c.name == format!("r{n}") && c.revoked_ms.is_none()).count();
        *wrong.entry("two tokens under one name").or_default() += u32::from(live != 1);

        let mut several = tokio::task::JoinSet::new();
        for k in 0..6 {
            let mut c = c.clone();
            let text = r#"forbid (principal, action == Saarthi::Action::"Exec", resource);"#.to_string();
            several.spawn(async move {
                // Three policies, each set and taken away.
                let id = format!("no{}", k / 2);
                match (k + n) % 2 {
                    0 => drop(c.set_policy(req(SetPolicyRequest { id, text })).await),
                    _ => drop(c.delete_policy(req(DeletePolicyRequest { id })).await),
                }
            });
        }
        several.join_all().await;
        let stored: Vec<String> = hub.db.policies().await.unwrap().into_iter().map(|(id, ..)| id).collect();
        *wrong.entry("a policy is there and not in force, or the other way round").or_default() +=
            u32::from(stored != audit(&hub));
    }
    assert!(wrong.values().all(|n| *n == 0), "of 100 each: {wrong:#?}");
}

/// Invites are made on the page: the owner's of a machine, whose link is told once, listed and taken back; and a member's
/// own.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_makes_lists_and_takes_back_invites() {
    let Setup { dir: _dir, hub, origin, mut c, mut page } = setup(None).await;
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner().link;
    enrol_with(&mut page, &link, &origin).await;
    let ask = json!({"kind": "machine", "person": "owner", "name": "box", "address": "http://hub:7700"});
    let (status, made) = page.post("/api/invites", ask).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    assert!(made["link"].as_str().unwrap().contains("&kind=machine&code=si_"));
    let (side, path) = (made["qr"]["side"].as_u64().unwrap(), made["qr"]["path"].as_str().unwrap());
    assert!(side >= 33 && path.starts_with("M0 0h1v1h-1z"), "{side}: {path}");
    let left = made["expires_ms"].as_i64().unwrap() - made["now_ms"].as_i64().unwrap();
    assert!((590_000..=600_000).contains(&left), "{left}");
    let (status, said) = page.post("/api/invites", json!({"kind": "client", "person": "owner"})).await;
    assert_eq!(status, StatusCode::CONFLICT, "this hub was not told where it is reached: {said}");
    let (_, all) = page.get("/api/invites").await;
    let one = &all["invites"][0];
    assert_eq!((one["state"].as_str(), one["by"].as_str()), (Some("open"), Some("Saarthi::Person::\"owner\"")));
    assert!(!all.to_string().contains("si_"), "the code is told once");
    let (status, _) = page.post(&format!("/api/invites/{}/withdraw", one["id"].as_str().unwrap()), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let (_, all) = page.get("/api/invites").await;
    assert_eq!(all["invites"][0]["state"], "withdrawn");
    // One is open as a passkey of its maker is removed, and that may have been a lost one.
    let (_, made) = page.post("/api/people/owner/link", json!({})).await;
    let mut other = Page { http: reqwest::Client::new(), base: origin.clone(), origin: origin.clone(), cookie: None };
    enrol_with(&mut other, made["link"].as_str().unwrap(), &origin).await;
    let ask = json!({"kind": "client", "person": "owner", "address": "http://hub:7700"});
    page.post("/api/invites", ask).await;
    let (_, me) = page.get("/api/me").await;
    let lost = me["passkeys"][1]["id"].as_str().unwrap();
    let (status, _) = page.call(reqwest::Method::DELETE, &format!("/api/passkeys/{lost}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, all) = page.get("/api/invites").await;
    assert_eq!(all["invites"][0]["state"], "withdrawn");
    let (_, policies) = page.get("/api/policies").await;
    assert!(policies["always"].as_str().unwrap().contains("a-machines-client"));
    drop(hub);
}

/// A client's last call is said in words, and by its name in the protocol only where the page does not know it.
#[test]
fn the_page_has_words_for_every_call() {
    let root = env!("CARGO_MANIFEST_DIR");
    let page = std::fs::read_to_string(format!("{root}/src/admin/app.js")).unwrap();
    let page = &page[page.find("const CALLS").unwrap()..page.find("const saysCall").unwrap()];
    let mut calls = 0;
    for version in ["v1", "v2"] {
        for file in std::fs::read_dir(format!("{root}/../proto/proto/saarthi/control/{version}")).unwrap() {
            let proto = std::fs::read_to_string(file.unwrap().path()).unwrap();
            for name in proto.lines().filter_map(|l| l.trim().strip_prefix("rpc ")?.split('(').next()) {
                assert!(page.contains(&format!(" {name}: \"")), "{name}");
                calls += 1;
            }
        }
    }
    assert!(calls > 90, "{calls}");
}

/// The page of projects: what an admin and a member see of it and may do there, whatever a project is called.
#[tokio::test(flavor = "multi_thread")]
async fn work_is_shown_by_project_to_whom_it_is_and_filed_by_rules_and_by_hand() {
    let Setup { dir: _dir, hub, origin, mut c, page: mut owner } = setup(None).await;
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner().link;
    enrol_with(&mut owner, &link, &origin).await;
    let (_, made) = owner.post("/api/people", json!({"name": "ana", "role": "member"})).await;
    let mut ana = Page { http: reqwest::Client::new(), base: origin.clone(), origin: origin.clone(), cookie: None };
    enrol_with(&mut ana, made["link"].as_str().unwrap(), &origin).await;
    let phone = json!({"kind": "client", "name": "ana-phone", "person": "ana"});
    assert_eq!(ana.post("/api/tokens", phone).await.0, StatusCode::OK);

    // A name is what anybody called it.
    let odd = "<img src=x onerror=alert(1)>/../?a=1&b#c%2F\u{202e}";
    let now = saarthi_hub::node_service::now_ms();
    let (node, _) = hub.db.register_node("test-node", "0", now).await.unwrap();
    for (id, by, cwd, project, ended) in [
        ("o1", "client:test-client", "/home/ank/w/app", odd, None),
        ("o2", "client:test-client", "/home/ank/w/app/src", "", Some(now - 1000)),
        ("o3", "client:test-client", "/home/ank/notes", "__proto__", Some(now - 40 * 86_400_000)),
        ("a1", "client:ana-phone", "/home/ank/w/app", "", Some(now - 2000)),
        ("a2", "client:ana-phone", "/srv/x", "hers", Some(now - 3000)),
    ] {
        let labels = if project.is_empty() { vec![] } else { vec![("project".to_string(), project.to_string())] };
        let labels = labels.into_iter().collect();
        hub.db.record_launch(&node, id, by, &labels, &Default::default(), &Default::default()).await.unwrap();
        let s = saarthi_proto::event::v1::Session {
            id: id.into(),
            harness: "h".into(),
            cwd: cwd.into(),
            started_ms: 1,
            ended_ms: ended,
            ..Default::default()
        };
        hub.db.store_session(&node, &s).await.unwrap();
    }
    let names = |work: &Value| -> Vec<String> {
        let mut all: Vec<String> =
            work["projects"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().into()).collect();
        all.sort();
        all
    };
    let (_, all) = owner.get("/api/work").await;
    assert_eq!(names(&all), [odd, "__proto__", "hers"]);
    assert_eq!(
        (&all["none"], &all["places"][0]["name"], &all["places"][0]["sessions"]),
        (&json!(2), &json!("~/w/app"), &json!(1))
    );
    let (_, hers) = ana.get("/api/work").await;
    assert_eq!(
        (names(&hers), &hers["none"], &hers["may"]),
        (vec!["hers".to_string()], &json!(1), &json!({"own": true, "everyone": false}))
    );
    assert!(!hers.to_string().contains("onerror"), "{hers}");

    let rows = |r: &Value| -> Vec<String> {
        r["sessions"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().into()).collect()
    };
    let of = |name: &str| {
        let url =
            reqwest::Url::parse_with_params("http://x/api/work/sessions?ended=true", [("project", name)]).unwrap();
        format!("{}?{}", url.path(), url.query().unwrap())
    };
    let (_, its) = owner.get(&of(odd)).await;
    assert_eq!((rows(&its), &its["of"]), (vec!["o1".to_string()], &json!(1)));
    assert_eq!(
        (&its["sessions"][0]["by"], &its["sessions"][0]["may"]),
        (&json!({}), &json!(true)),
        "nobody wrote down who"
    );
    let (_, its) = ana.get(&of(odd)).await;
    assert_eq!(
        (rows(&its).len(), &its["of"], &its["elsewhere"]),
        (0, &json!(0), &json!([])),
        "as of one that is not there"
    );
    assert_eq!(rows(&owner.get("/api/work/sessions?ended=true").await.1), ["o2", "a1"]);
    assert!(rows(&owner.get("/api/work/sessions?ended=true&words=%20ANA").await.1) == ["a1"]);
    assert!(rows(&owner.get("/api/work/sessions").await.1).is_empty(), "those that run");

    // A rule: said first, then made; and a member's for themselves alone.
    let rule = |person: &str, cwd: &str, project: &str, only_say: bool| json!({"person": person, "cwd": cwd, "project": project, "only_say": only_say});
    let (status, would) = owner.post("/api/rules", rule("", "~/w", odd, true)).await;
    assert_eq!((status, would), (StatusCode::OK, json!({"gain": 2, "lose": 0})));
    assert!(owner.get("/api/work").await.1["rules"].as_array().unwrap().is_empty(), "nothing was set");
    for person in ["", "owner"] {
        assert_eq!(ana.post("/api/rules", rule(person, "~/w", "x", true)).await.0, StatusCode::FORBIDDEN);
    }
    owner.post("/api/rules", rule("", "~/w", odd, false)).await;
    owner.post("/api/rules", rule("", "/srv", odd, false)).await;
    let (_, all) = owner.get("/api/work").await;
    let ids: Vec<&str> = all["rules"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert!(ids.len() == 2 && ids[0] != ids[1], "{ids:?}");
    assert!(ids.iter().all(|id| id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')), "{ids:?}");
    assert_eq!(all["none"], 0);
    let (_, hers) = ana.get("/api/work").await;
    assert!(hers["rules"].as_array().unwrap().is_empty() && names(&hers).contains(&odd.to_string()));
    assert_eq!(ana.get(&of(odd)).await.1["sessions"][0]["by"], json!({"rule": ""}));
    assert_eq!(ana.post("/api/rules", rule("ana", "~/w", "hers", false)).await.1, json!({"gain": 1, "lose": 0}));
    // The admin's page says of a session that counts for both.
    let (_, its) = owner.get(&of(odd)).await;
    assert_eq!(its["elsewhere"], json!([{"person": "ana", "project": "hers", "sessions": 1}]));
    let (_, its) = owner.get(&of("hers")).await;
    let a1 = its["sessions"].as_array().unwrap().iter().find(|s| s["id"] == "a1").unwrap().clone();
    assert_eq!((&a1["held"], &a1["by"]), (&json!({"project": odd}), &json!({"rule": "hers"})));

    // One that is changed is the same rule, for somebody else too, and keeps what it gives beside.
    let (_, all) = owner.get("/api/work").await;
    let home =
        all["rules"].as_array().unwrap().iter().find(|r| r["cwd"] == "~/w" && r["person"] == "").unwrap().clone();
    let mut with_team =
        hub.db.rules().await.unwrap().into_iter().find(|r| r.cwd == "~/w" && r.person.is_empty()).unwrap();
    with_team.labels.insert("team".into(), "x".into());
    hub.db.set_rule(&with_team, false).await.unwrap();
    let change = json!({"of": {"person": "", "id": home["id"]}, "person": "ana", "cwd": "~/w", "project": "app"});
    assert_eq!(ana.post("/api/rules", change.clone()).await.0, StatusCode::NOT_FOUND, "she is told of none");
    let (status, done) = owner.post("/api/rules", change.clone()).await;
    assert_eq!((status, &done["lose"]), (StatusCode::OK, &json!(2)), "o2 loses it, and o1 the team: {done}");
    let (_, all) = owner.get("/api/work").await;
    let moved = all["rules"].as_array().unwrap().iter().find(|r| r["project"] == "app").unwrap();
    assert_eq!((&moved["person"], &moved["others"]), (&json!("ana"), &json!({"team": "x"})));
    assert_eq!(owner.post("/api/rules", change).await.0, StatusCode::NOT_FOUND, "it is there no more");
    // It is an admin's word: she sees it and by whom it is, and may not change it.
    let (_, hers) = ana.get("/api/work").await;
    let theirs = hers["rules"].as_array().unwrap().iter().find(|r| r["project"] == "app").unwrap();
    assert_eq!((&theirs["may"], &theirs["set_by"]), (&json!(false), &json!("owner")));
    let hers = json!({"of": {"person": "ana", "id": moved["id"]}, "person": "ana", "cwd": "/x", "project": "x"});
    assert_eq!(ana.post("/api/rules", hers).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        ana.post("/api/rules/remove", json!({"person": "ana", "id": moved["id"]})).await.0,
        StatusCode::FORBIDDEN
    );
    let gone = json!({"person": "ana", "id": moved["id"], "only_say": true});
    let (status, would) = owner.post("/api/rules/remove", gone.clone()).await;
    assert_eq!((status, &would["lose"]), (StatusCode::OK, &json!(1)));
    assert!(owner.get("/api/work").await.1.to_string().contains("\"app\""), "it was only said");
    assert_eq!(ana.post("/api/rules/remove", json!({"person": "", "id": "none"})).await.0, StatusCode::FORBIDDEN);

    // Several at once, on all or none.
    let to = |ids: &[&str], project: Value| json!({"sessions": ids, "project": project});
    assert_eq!(ana.post("/api/work/move", to(&["a1", "o1"], json!("mine"))).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ana.post("/api/work/move", to(&["a1"], json!("  "))).await.0, StatusCode::BAD_REQUEST);
    let too_many = json!({"sessions": vec!["a1"; 1001], "project": "mine"});
    assert_eq!(ana.post("/api/work/move", too_many).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(ana.post("/api/work/move", to(&["a1", "a2"], json!(" mine "))).await.0, StatusCode::OK);
    let (_, its) = ana.get(&of("mine")).await;
    assert_eq!(
        (rows(&its), &its["sessions"][0]["by"]),
        (vec!["a1".to_string(), "a2".into()], &json!({"person": "ana"}))
    );
    assert_eq!(owner.post("/api/work/move", to(&["a2"], Value::Null)).await.0, StatusCode::OK);
    assert_eq!(rows(&ana.get("/api/work/sessions?ended=true").await.1), ["a2"]);
    // And nobody who is not signed in.
    let mut nobody = Page { http: reqwest::Client::new(), base: origin.clone(), origin, cookie: None };
    for path in ["/api/work", "/api/work/sessions"] {
        assert_eq!(nobody.get(path).await.0, StatusCode::UNAUTHORIZED);
    }
}

/// To look at the page is to ask for nothing that one may not: the record of refusals is for what somebody tried to do.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_refused_anything_by_looking_at_the_page() {
    let Setup { dir: _dir, hub, origin, mut c, page: mut owner } = setup(Some(KEY)).await;
    let link = c.enrol_admin(req(EnrolAdminRequest { person: "owner".into() })).await.unwrap().into_inner().link;
    enrol_with(&mut owner, &link, &origin).await;
    hub.db.register_node("test-node", "0", 1).await.unwrap();
    let account = json!({"name": "team", "token": "sk-ant-oat01-team", "person": "owner"});
    assert_eq!(owner.post("/api/accounts", account).await.0, StatusCode::OK);
    let rule = |person: &str| json!({"person": person, "cwd": "~/w", "project": "x", "only_say": false});
    assert_eq!(owner.post("/api/rules", rule("")).await.0, StatusCode::OK);
    for role in ["member", "monitor"] {
        let name = format!("a-{role}");
        let (_, made) = owner.post("/api/people", json!({"name": name, "role": role})).await;
        assert_eq!(owner.post("/api/rules", rule(&name)).await.0, StatusCode::OK);
        let mut page =
            Page { http: reqwest::Client::new(), base: origin.clone(), origin: origin.clone(), cookie: None };
        enrol_with(&mut page, made["link"].as_str().unwrap(), &origin).await;
        // As `app.js` asks for them: some only of whoever may.
        let may = page.get("/api/me").await.1["may"].clone();
        let may = |what: &str| may[what] == true;
        let mut asks = vec!["people", "now", "used", "work", "work/sessions?ended=true", "projects"];
        asks.extend((may("tokens") || may("own_clients")).then_some("invites"));
        asks.extend(may("audit").then_some(["activity", "refusals"]).into_iter().flatten());
        asks.extend((may("audit") || may("policies")).then_some("policies"));
        for path in asks {
            assert_eq!(page.get(&format!("/api/{path}")).await.0, StatusCode::OK, "{role}: {path}");
        }
        // What was tried is written down, in its order and a moment later: once the last is there, so is all before it.
        assert_eq!(page.post("/api/rules", rule("")).await.0, StatusCode::FORBIDDEN);
        assert_eq!(page.post("/api/people", json!({"name": "bo", "role": "member"})).await.0, StatusCode::FORBIDDEN);
        let refused = async {
            loop {
                let all = hub.db.refusals(0, 100).await.unwrap();
                let its = all.into_iter().filter(|(_, r)| r.principal.contains(&name)).map(|(_, r)| r.action);
                let its: Vec<_> = its.collect();
                if its.first().is_some_and(|last| last != "ManageLabelRules") {
                    return its;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        let its = tokio::time::timeout(std::time::Duration::from_secs(10), refused).await.unwrap();
        assert_eq!(its[1..], ["ManageLabelRules"], "{role}: {its:?}");
    }
}
