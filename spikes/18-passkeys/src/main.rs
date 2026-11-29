//! Spike for EXP-20261127-1gz93p: a page of two buttons, register and sign in, over
//! webauthn-rs, served on plain HTTP (localhost is a secure context) or HTTPS with a
//! certificate from files. Registration asks for a discoverable credential with user
//! verification; sign-in offers no credential list, so the authenticator picks one and
//! the server learns the person from it.
//!
//! passkeys-spike <listen addr> <origin> [<cert.pem> <key.pem>]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use axum::extract::State;
use axum::response::Html;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use uuid::Uuid;
use webauthn_rs::prelude::*;

#[derive(Default)]
struct Store {
    names: HashMap<Uuid, String>,
    keys: HashMap<Uuid, Vec<Passkey>>,
    registering: Option<(Uuid, PasskeyRegistration)>,
    signing_in: Option<DiscoverableAuthentication>,
}

struct App {
    webauthn: Webauthn,
    store: Mutex<Store>,
}

type S = State<Arc<App>>;

fn fail(e: impl std::fmt::Display) -> Json<Value> {
    eprintln!("refused: {e}");
    Json(json!({"error": e.to_string()}))
}

async fn register_start(State(app): S, Json(body): Json<Value>) -> Json<Value> {
    let name = body["name"].as_str().unwrap_or("owner").to_string();
    let id = Uuid::new_v4();
    let (mut options, state) = match app.webauthn.start_passkey_registration(id, &name, &name, None) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    // webauthn-rs leaves the credential's residency to the authenticator; sign-in without
    // a user name needs it on the authenticator, so require it.
    let sel = options.public_key.authenticator_selection.get_or_insert_with(Default::default);
    sel.require_resident_key = true;
    sel.resident_key = Some(webauthn_rs_proto::ResidentKeyRequirement::Required);
    let mut store = app.store.lock().unwrap();
    store.names.insert(id, name);
    store.registering = Some((id, state));
    Json(serde_json::to_value(options).unwrap())
}

async fn register_finish(State(app): S, Json(cred): Json<RegisterPublicKeyCredential>) -> Json<Value> {
    let mut store = app.store.lock().unwrap();
    let Some((id, state)) = store.registering.take() else { return fail("no registration under way") };
    match app.webauthn.finish_passkey_registration(&cred, &state) {
        Ok(key) => {
            store.keys.entry(id).or_default().push(key);
            Json(json!({"registered": store.names[&id]}))
        }
        Err(e) => fail(e),
    }
}

async fn login_start(State(app): S) -> Json<Value> {
    match app.webauthn.start_discoverable_authentication() {
        Ok((options, state)) => {
            app.store.lock().unwrap().signing_in = Some(state);
            Json(serde_json::to_value(options).unwrap())
        }
        Err(e) => fail(e),
    }
}

async fn login_finish(State(app): S, Json(cred): Json<PublicKeyCredential>) -> Json<Value> {
    let mut store = app.store.lock().unwrap();
    let Some(state) = store.signing_in.take() else { return fail("no sign-in under way") };
    let (id, _) = match app.webauthn.identify_discoverable_authentication(&cred) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let keys: Vec<DiscoverableKey> = store.keys.get(&id).into_iter().flatten().map(DiscoverableKey::from).collect();
    match app.webauthn.finish_discoverable_authentication(&cred, state, &keys) {
        Ok(r) => Json(json!({"signed_in": store.names[&id], "user_verified": r.user_verified(), "counter": r.counter()})),
        Err(e) => fail(e),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let listen: SocketAddr = args.get(1).context("listen address")?.parse()?;
    let origin = Url::parse(args.get(2).context("origin")?)?;
    let rp_id = origin.host_str().context("origin host")?.to_string();
    let webauthn = WebauthnBuilder::new(&rp_id, &origin)?.rp_name("saarthi spike").build()?;
    let app = Arc::new(App { webauthn, store: Mutex::default() });
    let router = Router::new()
        .route("/", get(|| async { Html(include_str!("page.html")) }))
        .route("/register/start", post(register_start))
        .route("/register/finish", post(register_finish))
        .route("/login/start", post(login_start))
        .route("/login/finish", post(login_finish))
        .with_state(app);
    eprintln!("serving {origin} (RP ID {rp_id}) on {listen}");
    match (args.get(3), args.get(4)) {
        (Some(cert), Some(key)) => {
            let tls = axum_server::tls_rustls::RustlsConfig::from_pem_file(cert, key).await?;
            axum_server::bind_rustls(listen, tls).serve(router.into_make_service()).await?;
        }
        _ => axum::serve(tokio::net::TcpListener::bind(listen).await?, router).await?,
    }
    Ok(())
}
