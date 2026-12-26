//! The hub's admin page (ADR-0082, phase PHS-20261126-f3e51h item 18): a web page on a
//! listener of its own, signed in to with a passkey, whose calls are checked by the same
//! policies as the control service's, made as the person signed in.
//!
//! A person's first passkey comes from a one-time link (`EnrolAdmin`, `saarthi ctl admin
//! enrol`): single-use, for 24 hours, its code after the `#` so it never reaches a log.
//! Signing in asks the browser for any passkey of this hub's (a discoverable credential with
//! user verification), and the hub knows the person from it. A session is a cookie
//! (HttpOnly, Secure, SameSite=Strict) for 12 hours, kept by the hub as a hash. Passkeys
//! need a secure origin: HTTPS with a certificate the browser trusts, or plain HTTP on
//! `localhost`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use saarthi_proto::event::v1::HealthSample;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use tokio::net::TcpListener;
use webauthn_rs::prelude::*;

use crate::authz::Res;
use crate::db::Db;
use crate::node_service::{Hub, now_ms};

/// How long an enrolment link stays good.
pub const ENROL_MS: i64 = 24 * 3600 * 1000;
/// How long a sign-in lasts.
const SESSION_MS: i64 = 12 * 3600 * 1000;
/// How long the browser has to answer a registration or sign-in.
const CEREMONY_MS: i64 = 5 * 60 * 1000;
const COOKIE: &str = "saarthi_admin";

/// Checks the admin page's origin: HTTPS, or HTTP on `localhost`, with no path. The
/// passkeys' relying party is its host name.
pub fn origin(text: &str) -> Result<Url> {
    let url = Url::parse(text).with_context(|| format!("the admin origin {text}"))?;
    match (url.scheme(), url.host_str()) {
        ("https", Some(_)) => {}
        ("http", Some("localhost")) => {}
        _ => {
            bail!("the admin origin must be https://<name>[:port], or http://localhost:<port> to try it on one machine")
        }
    }
    if url.path() != "/" || url.query().is_some() {
        bail!("the admin origin is a scheme, a name and a port, with no path");
    }
    Ok(url)
}

/// The origin as a browser sends it in an `Origin` header and as links begin.
fn serialised(url: &Url) -> String {
    url.origin().ascii_serialization()
}

/// A random secret, base64url, with a prefix naming its kind.
fn secret(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the OS's random source");
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes))
}

fn hash(secret: &str) -> String {
    format!("{:x}", Sha256::digest(secret.as_bytes()))
}

/// Makes a one-time link that registers a passkey for `person` (`EnrolAdmin`), recorded as
/// made by `by`.
pub async fn enrol(db: &Db, origin: &str, person: &str, by: &str) -> Result<(String, i64)> {
    let code = secret("se_");
    let now = now_ms();
    let expires = now + ENROL_MS;
    sqlx::query(
        "INSERT INTO enrolments (hash, person, created_by, created_ms, expires_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(hash(&code))
    .bind(person)
    .bind(by)
    .bind(now)
    .bind(expires)
    .execute(&db.pool)
    .await?;
    Ok((format!("{origin}/enrol#{code}"), expires))
}

enum Ceremony {
    Enrol { hash: String, person: String, user_id: Uuid, state: PasskeyRegistration },
    SignIn(DiscoverableAuthentication),
}

pub struct Admin {
    hub: Hub,
    webauthn: Webauthn,
    origin: String,
    /// Registrations and sign-ins under way, by a random id the page sends back.
    ceremonies: Mutex<HashMap<String, (i64, Ceremony)>>,
}

impl Admin {
    pub fn new(hub: Hub, origin: &Url) -> Result<Arc<Self>> {
        let rp_id = origin.host_str().context("the admin origin's host")?;
        let webauthn = WebauthnBuilder::new(rp_id, origin)?.rp_name("saarthi hub").build()?;
        Ok(Arc::new(Self { hub, webauthn, origin: serialised(origin), ceremonies: Mutex::default() }))
    }

    fn begin(&self, c: Ceremony) -> String {
        let id = secret("");
        let now = now_ms();
        let mut all = self.ceremonies.lock().unwrap();
        all.retain(|_, (t, _)| now - *t < CEREMONY_MS);
        all.insert(id.clone(), (now, c));
        id
    }

    fn take(&self, id: &str) -> Result<Ceremony, ApiError> {
        match self.ceremonies.lock().unwrap().remove(id) {
            Some((t, c)) if now_ms() - t < CEREMONY_MS => Ok(c),
            _ => Err(ApiError::new(StatusCode::BAD_REQUEST, "this attempt timed out; start again")),
        }
    }

    /// The person signed in with the request's cookie, if they still are a person.
    async fn person(&self, headers: &HeaderMap) -> Result<String, ApiError> {
        let Some(cookie) = session_cookie(headers) else { return Err(ApiError::signed_out()) };
        let row = sqlx::query("SELECT person FROM admin_sessions WHERE hash = ?1 AND expires_ms > ?2")
            .bind(hash(&cookie))
            .bind(now_ms())
            .fetch_optional(&self.hub.db.pool)
            .await
            .map_err(ApiError::internal)?;
        match row.map(|r| r.get::<String, _>("person")) {
            Some(p) if self.hub.authz.is_person(&p) => Ok(p),
            _ => Err(ApiError::signed_out()),
        }
    }

    /// Signs `person` in: a session row and its cookie.
    async fn sign_in(&self, person: &str) -> Result<Response, ApiError> {
        let cookie = secret("");
        let now = now_ms();
        let db = &self.hub.db.pool;
        sqlx::query("DELETE FROM admin_sessions WHERE expires_ms <= ?1")
            .bind(now)
            .execute(db)
            .await
            .map_err(ApiError::internal)?;
        sqlx::query("INSERT INTO admin_sessions (hash, person, created_ms, expires_ms) VALUES (?1, ?2, ?3, ?4)")
            .bind(hash(&cookie))
            .bind(person)
            .bind(now)
            .bind(now + SESSION_MS)
            .execute(db)
            .await
            .map_err(ApiError::internal)?;
        tracing::info!(%person, "signed in to the admin page");
        let set =
            format!("{COOKIE}={cookie}; Path=/; Max-Age={}; HttpOnly; Secure; SameSite=Strict", SESSION_MS / 1000);
        Ok(([(header::SET_COOKIE, set)], Json(json!({"person": person}))).into_response())
    }

    async fn passkeys_of(&self, person: &str) -> Result<Vec<(String, String, Passkey, i64, Option<i64>)>, ApiError> {
        let rows = sqlx::query(
            "SELECT id, user_id, passkey, created_ms, last_used_ms FROM passkeys WHERE person = ?1 ORDER BY created_ms",
        )
        .bind(person)
        .fetch_all(&self.hub.db.pool)
        .await
        .map_err(ApiError::internal)?;
        rows.iter()
            .map(|r| {
                let key: Passkey = serde_json::from_str(r.get("passkey")).map_err(ApiError::internal)?;
                Ok((r.get("id"), r.get("user_id"), key, r.get("created_ms"), r.get("last_used_ms")))
            })
            .collect()
    }
}

fn session_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|kv| kv.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
}

/// A failed call: a status and what to tell the person.
pub struct ApiError(StatusCode, String);

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self(status, message.into())
    }
    fn signed_out() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "not signed in")
    }
    fn internal(e: impl std::fmt::Display) -> Self {
        tracing::warn!(error = %e, "admin page");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "the hub failed; its log says why")
    }
    fn refused(e: impl std::fmt::Display) -> Self {
        Self::new(StatusCode::BAD_REQUEST, format!("the passkey was not accepted: {e}"))
    }
}

impl From<tonic::Status> for ApiError {
    fn from(s: tonic::Status) -> Self {
        let status = match s.code() {
            tonic::Code::PermissionDenied => StatusCode::FORBIDDEN,
            tonic::Code::NotFound => StatusCode::NOT_FOUND,
            tonic::Code::InvalidArgument => StatusCode::BAD_REQUEST,
            tonic::Code::AlreadyExists | tonic::Code::FailedPrecondition => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        Self(status, s.message().to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

type S = State<Arc<Admin>>;
type Answer = Result<Response, ApiError>;

fn ok(v: Value) -> Answer {
    Ok(Json(v).into_response())
}

/// Registration and sign-in options as the page hands them to the browser.
fn options(ceremony: String, options: impl serde::Serialize) -> Answer {
    ok(json!({"ceremony": ceremony, "options": options}))
}

#[derive(serde::Deserialize)]
struct EnrolStart {
    code: String,
}

async fn enrol_start(State(a): S, Json(body): Json<EnrolStart>) -> Answer {
    let h = hash(&body.code);
    let row = sqlx::query("SELECT person FROM enrolments WHERE hash = ?1 AND used_ms IS NULL AND expires_ms > ?2")
        .bind(&h)
        .bind(now_ms())
        .fetch_optional(&a.hub.db.pool)
        .await
        .map_err(ApiError::internal)?;
    let Some(person) = row.map(|r| r.get::<String, _>("person")) else {
        return Err(ApiError::new(StatusCode::GONE, "this link was used or has expired; ask an admin for another"));
    };
    let existing = a.passkeys_of(&person).await?;
    // One WebAuthn user per person, so their passkeys sit together on a device.
    let user_id = match existing.first() {
        Some((_, u, ..)) => Uuid::parse_str(u).map_err(ApiError::internal)?,
        None => Uuid::new_v4(),
    };
    let exclude = existing.iter().map(|(_, _, k, ..)| k.cred_id().clone()).collect();
    let (mut ccr, state) =
        a.webauthn.start_passkey_registration(user_id, &person, &person, Some(exclude)).map_err(ApiError::internal)?;
    // webauthn-rs leaves residency to the authenticator; signing in without a name needs
    // the passkey kept on it.
    let sel = ccr.public_key.authenticator_selection.get_or_insert_with(Default::default);
    sel.require_resident_key = true;
    sel.resident_key = Some(webauthn_rs_proto::ResidentKeyRequirement::Required);
    let id = a.begin(Ceremony::Enrol { hash: h, person, user_id, state });
    options(id, ccr)
}

#[derive(serde::Deserialize)]
struct EnrolFinish {
    ceremony: String,
    credential: RegisterPublicKeyCredential,
}

async fn enrol_finish(State(a): S, Json(body): Json<EnrolFinish>) -> Answer {
    let Ceremony::Enrol { hash: h, person, user_id, state } = a.take(&body.ceremony)? else {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "not a registration"));
    };
    let key = a.webauthn.finish_passkey_registration(&body.credential, &state).map_err(ApiError::refused)?;
    let now = now_ms();
    let mut tx = a.hub.db.pool.begin().await.map_err(ApiError::internal)?;
    // The link is spent here, by whichever registration finishes first.
    let spent =
        sqlx::query("UPDATE enrolments SET used_ms = ?1 WHERE hash = ?2 AND used_ms IS NULL AND expires_ms > ?1")
            .bind(now)
            .bind(&h)
            .execute(&mut *tx)
            .await
            .map_err(ApiError::internal)?;
    if spent.rows_affected() != 1 {
        return Err(ApiError::new(StatusCode::GONE, "this link was used or has expired; ask an admin for another"));
    }
    sqlx::query("INSERT INTO passkeys (id, person, user_id, passkey, created_ms) VALUES (?1, ?2, ?3, ?4, ?5)")
        .bind(URL_SAFE_NO_PAD.encode(key.cred_id()))
        .bind(&person)
        .bind(user_id.to_string())
        .bind(serde_json::to_string(&key).map_err(ApiError::internal)?)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;
    tracing::info!(%person, "passkey registered for the admin page");
    a.sign_in(&person).await
}

async fn signin_start(State(a): S) -> Answer {
    let (rcr, state) = a.webauthn.start_discoverable_authentication().map_err(ApiError::internal)?;
    options(a.begin(Ceremony::SignIn(state)), rcr)
}

#[derive(serde::Deserialize)]
struct SignInFinish {
    ceremony: String,
    credential: PublicKeyCredential,
}

async fn signin_finish(State(a): S, Json(body): Json<SignInFinish>) -> Answer {
    let Ceremony::SignIn(state) = a.take(&body.ceremony)? else {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "not a sign-in"));
    };
    let (user_id, _) = a.webauthn.identify_discoverable_authentication(&body.credential).map_err(ApiError::refused)?;
    let unknown = || ApiError::new(StatusCode::UNAUTHORIZED, "this hub does not know that passkey");
    let row = sqlx::query("SELECT person FROM passkeys WHERE user_id = ?1 LIMIT 1")
        .bind(user_id.to_string())
        .fetch_optional(&a.hub.db.pool)
        .await
        .map_err(ApiError::internal)?;
    let person: String = row.map(|r| r.get("person")).ok_or_else(unknown)?;
    if !a.hub.authz.is_person(&person) {
        return Err(unknown());
    }
    let mut keys = a.passkeys_of(&person).await?;
    let discoverable: Vec<DiscoverableKey> = keys.iter().map(|(_, _, k, ..)| k.into()).collect();
    let result = a
        .webauthn
        .finish_discoverable_authentication(&body.credential, state, &discoverable)
        .map_err(ApiError::refused)?;
    if let Some((id, _, key, ..)) = keys.iter_mut().find(|(_, _, k, ..)| k.cred_id() == result.cred_id()) {
        key.update_credential(&result);
        sqlx::query("UPDATE passkeys SET passkey = ?1, last_used_ms = ?2 WHERE id = ?3")
            .bind(serde_json::to_string(key).map_err(ApiError::internal)?)
            .bind(now_ms())
            .bind(&*id)
            .execute(&a.hub.db.pool)
            .await
            .map_err(ApiError::internal)?;
    }
    a.sign_in(&person).await
}

async fn signout(State(a): S, headers: HeaderMap) -> Answer {
    if let Some(cookie) = session_cookie(&headers) {
        sqlx::query("DELETE FROM admin_sessions WHERE hash = ?1")
            .bind(hash(&cookie))
            .execute(&a.hub.db.pool)
            .await
            .map_err(ApiError::internal)?;
    }
    let clear = format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict");
    Ok(([(header::SET_COOKIE, clear)], Json(json!({}))).into_response())
}

async fn me(State(a): S, headers: HeaderMap) -> Answer {
    let person = a.person(&headers).await?;
    let passkeys: Vec<Value> = a
        .passkeys_of(&person)
        .await?
        .into_iter()
        .map(|(id, _, _, created, used)| json!({"id": id, "created_ms": created, "last_used_ms": used}))
        .collect();
    let may = |action| a.hub.authz.allows_person(&person, action, Res::Hub, json!({}));
    ok(json!({
        "person": person,
        "passkeys": passkeys,
        "may": {
            "audit": may("ViewAudit"),
            "people": may("ManagePeople"),
            "tokens": may("ManageTokens"),
            "policies": may("ManagePolicies"),
            "own_clients": a.hub.authz.allows_person(&person, "ManageClients", Res::Person(&person), json!({})),
        },
    }))
}

/// Removes a passkey: one's own, but never the last, or anyone's with `ManagePeople`.
async fn remove_passkey(State(a): S, headers: HeaderMap, UrlPath(id): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    let row = sqlx::query("SELECT person FROM passkeys WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&a.hub.db.pool)
        .await
        .map_err(ApiError::internal)?;
    let Some(owner) = row.map(|r| r.get::<String, _>("person")) else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "no such passkey"));
    };
    if owner == person {
        if a.passkeys_of(&person).await?.len() < 2 {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "this is your last passkey: add another before removing it",
            ));
        }
    } else {
        a.hub.authz.check_person(&person, "ManagePeople", Res::Hub, json!({}))?;
    }
    sqlx::query("DELETE FROM passkeys WHERE id = ?1")
        .bind(&id)
        .execute(&a.hub.db.pool)
        .await
        .map_err(ApiError::internal)?;
    tracing::info!(%person, %owner, "passkey removed");
    ok(json!({}))
}

#[derive(serde::Deserialize)]
struct Page {
    #[serde(default)]
    before: i64,
}

/// The refusals the policies made, newest first (`ViewAudit`).
async fn refusals(State(a): S, headers: HeaderMap, Query(page): Query<Page>) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ViewAudit", Res::Hub, json!({}))?;
    let rows = a.hub.db.refusals(page.before, 100).await.map_err(ApiError::internal)?;
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|(id, r)| {
            json!({"id": id, "time_ms": r.time_ms, "principal": r.principal, "action": r.action, "resource": r.resource, "reason": r.reason})
        })
        .collect();
    ok(json!({"refusals": rows}))
}

/// A call that changes something must come from the page itself: its `Origin` is the
/// admin origin. With the SameSite cookie this keeps other sites' pages out. A GET or HEAD
/// changes nothing, and a HEAD (`curl -I`) carries no `Origin`.
async fn same_origin(State(a): S, request: Request, next: Next) -> Response {
    if request.method() != Method::GET && request.method() != Method::HEAD {
        let from = request.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok());
        if from != Some(a.origin.as_str()) {
            return ApiError::new(StatusCode::FORBIDDEN, "not from the admin page").into_response();
        }
    }
    // What was begun is done wholly, though the page is closed meanwhile.
    let mut response = crate::activity::to_its_end(next.run(request)).await;
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; font-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"),
    );
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn asset(kind: &'static str, body: impl IntoResponse) -> Response {
    ([(header::CONTENT_TYPE, kind)], body).into_response()
}

/// The shapes and fonts of the design, as `nix run .#design -- web --write` drew them
/// (docs/design/README.md). They are files of their own: the page's policy takes nothing inline.
macro_rules! drawn {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../../../../design/web/", $name)).as_slice())),*]
    };
}
const DRAWN: [(&str, &[u8]); 19] = drawn![
    "icon.svg",
    "leaves.svg",
    "leaves-down.svg",
    "turn.svg",
    "wheel.svg",
    "wheel-small.svg",
    "saarthi.svg",
    "look-dusk.svg",
    "look-soot.svg",
    "look-lac.svg",
    "look-day.svg",
    "sign-note.svg",
    "sign-needs.svg",
    "sign-fail.svg",
    "SaarthiMono-400.woff2",
    "SaarthiMono-600.woff2",
    "AnekDevanagari-600.woff2",
    "OFL-Plex.txt",
    "OFL-Anek.txt",
];

/// How the page names the person acting, in the record of what they changed.
fn by(person: &str) -> String {
    format!("Saarthi::Person::\"{person}\"")
}

/// People and secrets (phase PHS-20261126-f3e51h item 20): everyone and every token to one
/// who may manage people or tokens; to anyone else, themselves, their own tokens and the accounts they may see.
async fn people(State(a): S, headers: HeaderMap) -> Answer {
    let person = a.person(&headers).await?;
    let may = |action| a.hub.authz.allows_person(&person, action, Res::Hub, json!({}));
    let (people_, tokens_) = (may("ManagePeople"), may("ManageTokens"));
    let (mut people, mut tokens) = (crate::people::people(&a.hub).await?, crate::people::credentials(&a.hub).await?);
    let mut accounts = crate::accounts::list(&a.hub).await?;
    if !people_ {
        people.retain(|p| p.name == person);
    }
    if !tokens_ {
        tokens.retain(|t| t.person == person);
        accounts.retain(|x| x["name"].as_str().is_some_and(|name| a.hub.person_views_account(&person, name)));
    }
    ok(json!({
        "people": people,
        "tokens": tokens,
        "accounts": accounts,
        "secrets_key": a.hub.secrets_key.is_some(),
        "may": {
            "people": people_,
            "tokens": tokens_,
            "own_clients": a.hub.authz.allows_person(&person, "ManageClients", Res::Person(&person), json!({})),
        },
    }))
}

#[derive(serde::Deserialize)]
struct Onboard {
    name: String,
    role: String,
}

/// Onboards a person and makes their first enrolment link.
async fn onboard(State(a): S, headers: HeaderMap, Json(body): Json<Onboard>) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ManagePeople", Res::Hub, json!({}))?;
    crate::people::onboard(&a.hub, &body.name, &body.role, &by(&person)).await?;
    let (link, expires_ms) = enrol(&a.hub.db, &a.origin, &body.name, &by(&person)).await.map_err(ApiError::internal)?;
    ok(json!({"link": link, "expires_ms": expires_ms}))
}

/// Another enrolment link for a person, for a further device.
async fn person_link(State(a): S, headers: HeaderMap, UrlPath(name): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ManagePeople", Res::Hub, json!({}))?;
    let _changing = a.hub.changing.lock().await;
    if !a.hub.authz.is_person(&name) {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "no such person"));
    }
    let (link, expires_ms) = enrol(&a.hub.db, &a.origin, &name, &by(&person)).await.map_err(ApiError::internal)?;
    ok(json!({"link": link, "expires_ms": expires_ms}))
}

async fn offboard(State(a): S, headers: HeaderMap, UrlPath(name): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ManagePeople", Res::Hub, json!({}))?;
    if name == person {
        return Err(ApiError::new(StatusCode::CONFLICT, "you cannot offboard yourself"));
    }
    crate::people::offboard(&a.hub, &name, &by(&person)).await?;
    ok(json!({}))
}

/// Who may change a token: a person's own clients are theirs (`ManageClients` on them);
/// anything else is `ManageTokens`.
fn may_change_token(a: &Admin, person: &str, kind: crate::people::Kind, holder: &str) -> Result<(), ApiError> {
    match kind {
        crate::people::Kind::Client => {
            a.hub.authz.check_person(person, "ManageClients", Res::Person(holder), json!({}))?
        }
        crate::people::Kind::Node => a.hub.authz.check_person(person, "ManageTokens", Res::Hub, json!({}))?,
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct NewToken {
    kind: String,
    name: String,
    person: String,
    #[serde(default)]
    app: String,
    #[serde(default)]
    device: String,
}

/// A new client or node token, shown in the answer this once.
async fn add_token(State(a): S, headers: HeaderMap, Json(body): Json<NewToken>) -> Answer {
    let person = a.person(&headers).await?;
    let kind = crate::people::Kind::parse(&body.kind)
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "a token is a client's or a node's"))?;
    may_change_token(&a, &person, kind, &body.person)?;
    let (id, token) =
        crate::people::add_token(&a.hub, kind, &body.name, &body.person, &body.app, &body.device, &by(&person)).await?;
    ok(json!({"id": id, "token": token}))
}

#[derive(serde::Deserialize)]
struct Device {
    device: String,
}

/// What a client is, said later.
async fn set_device(State(a): S, headers: HeaderMap, UrlPath(id): UrlPath<String>, Json(body): Json<Device>) -> Answer {
    let person = a.person(&headers).await?;
    let (kind, _, holder) = crate::people::token_owner(&a.hub.db, &id).await?;
    may_change_token(&a, &person, kind, &holder)?;
    crate::people::set_device(&a.hub, &id, &body.device).await?;
    ok(json!({}))
}

async fn revoke_token(State(a): S, headers: HeaderMap, UrlPath(id): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    let (kind, _, holder) = crate::people::token_owner(&a.hub.db, &id).await?;
    may_change_token(&a, &person, kind, &holder)?;
    crate::people::revoke_token(&a.hub, &id, &by(&person)).await?;
    ok(json!({}))
}

/// A new token in place of one, which is revoked; shown in the answer this once.
async fn rotate_token(State(a): S, headers: HeaderMap, UrlPath(id): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    let (kind, _, holder) = crate::people::token_owner(&a.hub.db, &id).await?;
    may_change_token(&a, &person, kind, &holder)?;
    let (id, token) = crate::people::rotate_token(&a.hub, &id, &by(&person)).await?;
    ok(json!({"id": id, "token": token}))
}

#[derive(serde::Deserialize)]
struct NewAccount {
    name: String,
    token: String,
    person: String,
}

async fn add_account(State(a): S, headers: HeaderMap, Json(body): Json<NewAccount>) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ManageTokens", Res::Hub, json!({}))?;
    crate::accounts::add(&a.hub, &body.name, &body.token, &body.person, &by(&person)).await?;
    ok(json!({}))
}

async fn revoke_account(State(a): S, headers: HeaderMap, UrlPath(name): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ManageTokens", Res::Hub, json!({}))?;
    crate::accounts::revoke(&a.hub, &name, &by(&person)).await?;
    ok(json!({}))
}

/// Who may see the policies: one who may manage them, or read the audit.
fn may_view_policies(a: &Admin, person: &str) -> Result<bool, ApiError> {
    let may = |action| a.hub.authz.allows_person(person, action, Res::Hub, json!({}));
    let edit = may("ManagePolicies");
    if !edit && !may("ViewAudit") {
        a.hub.authz.check_person(person, "ManagePolicies", Res::Hub, json!({}))?;
    }
    Ok(edit)
}

/// The policies (phase PHS-20261126-f3e51h item 21): the bootstrap set and where it is read
/// from, the stored ones with who set them, and what the page offers for trying a request
/// (the schema's actions, and the entities the hub knows, by type).
async fn policies(State(a): S, headers: HeaderMap) -> Answer {
    let person = a.person(&headers).await?;
    let edit = may_view_policies(&a, &person)?;
    let (bootstrap, source) = a.hub.authz.bootstrap();
    let stored: Vec<Value> = a
        .hub
        .db
        .policies()
        .await
        .map_err(ApiError::internal)?
        .into_iter()
        .map(|(id, text, updated_ms, updated_by)| json!({"id": id, "text": text, "updated_ms": updated_ms, "updated_by": updated_by}))
        .collect();
    ok(json!({
        "bootstrap": bootstrap,
        "bootstrap_source": source,
        "stored": stored,
        "may_edit": edit,
        "actions": a.hub.authz.actions(),
        "entities": a.hub.authz.entity_ids(500),
        "person": person,
    }))
}

#[derive(serde::Deserialize)]
struct Draft {
    /// The stored policy changed: set to `text`, or removed when `text` is absent.
    id: String,
    text: Option<String>,
}

/// Whether the stored policies with the draft fit the schema, as saving would check.
async fn check_policy(State(a): S, headers: HeaderMap, Json(d): Json<Draft>) -> Answer {
    let person = a.person(&headers).await?;
    may_view_policies(&a, &person)?;
    match a.hub.authz.fit(&a.hub.stored_with(&d.id, d.text.as_deref())) {
        Ok(()) => ok(json!({"fits": true})),
        Err(e) => ok(json!({"fits": false, "error": format!("{e:#}")})),
    }
}

#[derive(serde::Deserialize)]
struct Uid {
    #[serde(rename = "type")]
    kind: String,
    id: String,
}

#[derive(serde::Deserialize)]
struct TryRequest {
    principal: Uid,
    action: String,
    resource: Uid,
    #[serde(default)]
    context: Option<Value>,
    /// A change to try it with, beside the policies in force.
    #[serde(default)]
    draft: Option<Draft>,
}

fn trial_json(t: &crate::authz::Trial) -> Value {
    json!({
        "allowed": t.allowed,
        "reasons": t.reasons.iter().map(|(part, name)| json!({"part": part, "policy": name})).collect::<Vec<_>>(),
        "errors": t.errors,
    })
}

/// What a request comes to under the policies in force and, with a draft, under the draft:
/// allowed or not and which policies decided it. Nothing is saved.
async fn try_policy(State(a): S, headers: HeaderMap, Json(r): Json<TryRequest>) -> Answer {
    let person = a.person(&headers).await?;
    may_view_policies(&a, &person)?;
    let context = r.context.unwrap_or_else(|| json!({}));
    let (principal, resource) = ((&*r.principal.kind, &*r.principal.id), (&*r.resource.kind, &*r.resource.id));
    let change = r.draft.as_ref().map(|d| (&*d.id, d.text.as_deref()));
    let (now, draft) = a.hub.try_policies(principal, &r.action, resource, context, change)?;
    let draft = draft.as_ref().map(trial_json);
    ok(json!({"now": trial_json(&now), "draft": draft}))
}

#[derive(serde::Deserialize)]
struct PolicyText {
    text: String,
}

async fn save_policy(
    State(a): S,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Json(p): Json<PolicyText>,
) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ManagePolicies", Res::Hub, json!({}))?;
    a.hub.store_policy(&id, &p.text, &by(&person)).await?;
    ok(json!({}))
}

async fn delete_policy(State(a): S, headers: HeaderMap, UrlPath(id): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ManagePolicies", Res::Hub, json!({}))?;
    a.hub.remove_policy(&id, &by(&person)).await?;
    ok(json!({}))
}

/// The last hour of a machine's load, each part in per cent, oldest first. A sample that lacks one
/// (keep-awake's come alone) is left out of it.
fn load(samples: &[HealthSample]) -> Value {
    let of = |s: &HealthSample, name: &str| s.metrics.iter().find(|m| m.name == name).map(|m| m.value);
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    let share = |part: &str, whole: &str| -> Vec<f64> {
        samples.iter().filter_map(|s| Some(tenth(100.0 * of(s, part)? / of(s, whole).filter(|t| *t > 0.0)?))).collect()
    };
    json!({
        "cpu": samples.iter().filter_map(|s| of(s, "cpu.util_pct").map(tenth)).collect::<Vec<_>>(),
        "mem": share("mem.used_bytes", "mem.total_bytes"),
        "disk": share("disk.used_bytes", "disk.total_bytes"),
    })
}

/// Who uses the hub (phase PHS-20261126-f3e51h item 19): each person with their passkeys and
/// last sign-in (registering a passkey signs in too); each client and node with its last call, where it came from, the calls it
/// has open (its streams), the sessions it launched and its calls per hour over a week; and of a
/// node its last hour's load, where the person may read its health. `known` are the machines in the
/// order `ListNodes` has them, which their seals go by.
/// Reading it is `ViewAudit`, as the refusals are.
async fn activity(State(a): S, headers: HeaderMap) -> Answer {
    let person = a.person(&headers).await?;
    a.hub.authz.check_person(&person, "ViewAudit", Res::Hub, json!({}))?;
    let now = now_ms();
    let used = a.hub.used(now).await?;
    let row = |c: &crate::control::Caller| {
        let mut v = serde_json::to_value(c).expect("plain");
        v["name"] = json!(c.launcher.split_once(':').map_or("", |(_, name)| name));
        v
    };
    let clients: Vec<Value> = used.callers.iter().filter(|c| c.launcher.starts_with("client:")).map(row).collect();
    let mut known = HashMap::new();
    let mut order = Vec::new();
    for r in a.hub.db.nodes().await.map_err(ApiError::internal)? {
        let node = a.hub.node_view(r).await;
        let samples = match a.hub.authz.allows_person(&person, "GetHealth", Res::Node(&node.id), json!({})) {
            true => a.hub.db.health_since(&node.id, now - 3_600_000).await.map_err(ApiError::internal)?,
            false => Vec::new(),
        };
        order.push(node.name.clone());
        known.insert(node.name.clone(), (node, load(&samples)));
    }
    let nodes: Vec<Value> = used
        .callers
        .iter()
        .filter(|c| c.launcher.starts_with("node:"))
        .map(|c| {
            let mut v = row(c);
            let node = known.get(v["name"].as_str().unwrap_or_default());
            v["connected"] = json!(node.is_some_and(|(x, _)| x.connected));
            v["version"] = json!(node.map(|(x, _)| x.version.clone()).unwrap_or_default());
            v["app"] = json!(node.map(|(x, _)| x.app.clone()).unwrap_or_default());
            v["load"] = node.map_or_else(|| load(&[]), |(_, load)| load.clone());
            v
        })
        .collect();
    let mut people = crate::people::people(&a.hub).await?;
    people.retain(|p| p.offboarded_ms.is_none());
    people.sort_by(|a, b| a.name.cmp(&b.name));
    let people: Vec<Value> = people
        .into_iter()
        .map(|p| {
            let held = |rows: &[Value]| rows.iter().filter(|r| r["person"] == p.name.as_str()).count();
            json!({"person": p.name, "passkeys": p.passkeys, "last_signin_ms": p.last_signin_ms, "clients": held(&clients), "nodes": held(&nodes)})
        })
        .collect();
    ok(
        json!({"now_ms": now, "first_hour_ms": used.first_hour_ms, "people": people, "clients": clients, "nodes": nodes, "known": order}),
    )
}

/// How it stands now, asked for again every half minute: the windows of the accounts a person may see, and the sessions
/// that run.
async fn now(State(a): S, headers: HeaderMap) -> Answer {
    let person = a.person(&headers).await?;
    let account = |(x, usual): (crate::accounts::Account, Vec<String>)| {
        let windows = x.windows.map(|w| {
            json!({
                "time_ms": w.time_ms, "five_hour_pct": w.five_hour_pct, "five_hour_resets_s": w.five_hour_resets_s,
                "seven_day_pct": w.seven_day_pct, "seven_day_resets_s": w.seven_day_resets_s,
            })
        });
        let of = json!({
            "expires_ms": x.expires_ms, "expiry_set": x.expiry_set, "model": x.default_model, "usual_on": usual,
            "windows": windows,
        });
        (x.name, of)
    };
    let accounts: HashMap<String, Value> = a.hub.accounts_of(&person).await?.into_iter().map(account).collect();
    ok(json!({"now_ms": now_ms(), "accounts": accounts, "running": a.hub.running(&person).await?}))
}

/// What was used in the last thirty days, as far as the person may see the sessions, by account, person, machine and
/// client: asked for once the page stands, and seldom again.
async fn used(State(a): S, headers: HeaderMap) -> Answer {
    let person = a.person(&headers).await?;
    let now = now_ms();
    let mut all = a.hub.answered(&person, now - crate::stats::DAYS as i64 * 86_400_000).await?;
    all["now_ms"] = json!(now);
    all["used"] = json!(a.hub.uses_for(&person, now).await?);
    ok(all)
}

/// A machine's last day, when its row opens.
async fn machine_day(State(a): S, headers: HeaderMap, UrlPath(name): UrlPath<String>) -> Answer {
    let person = a.person(&headers).await?;
    ok(a.hub.day_of(&person, &name, now_ms()).await?)
}

pub fn router(admin: Arc<Admin>) -> Router {
    let page = || async {
        asset(
            "text/html; charset=utf-8",
            concat!(include_str!("page.html"), include_str!("../../../../design/web/sprite.svg")),
        )
    };
    let mut router = Router::new();
    for (name, body) in DRAWN {
        let kind = match name.rsplit_once('.') {
            Some((_, "svg")) => "image/svg+xml",
            Some((_, "woff2")) => "font/woff2",
            _ => "text/plain; charset=utf-8",
        };
        router = router.route(&format!("/{name}"), get(move || async move { asset(kind, body) }));
    }
    router
        .route("/", get(page))
        .route("/enrol", get(page))
        .route("/app.js", get(|| async { asset("text/javascript; charset=utf-8", include_str!("app.js")) }))
        .route("/look.js", get(|| async { asset("text/javascript; charset=utf-8", include_str!("look.js")) }))
        .route(
            "/app.css",
            get(|| async {
                asset(
                    "text/css; charset=utf-8",
                    concat!(
                        include_str!("../../../../design/tokens.css"),
                        include_str!("../../../../design/web/drawn.css"),
                        include_str!("../../../../design/web/page.css"),
                        include_str!("app.css")
                    ),
                )
            }),
        )
        .route("/api/enrol/start", post(enrol_start))
        .route("/api/enrol/finish", post(enrol_finish))
        .route("/api/signin/start", post(signin_start))
        .route("/api/signin/finish", post(signin_finish))
        .route("/api/signout", post(signout))
        .route("/api/me", get(me))
        .route("/api/passkeys/{id}", delete(remove_passkey))
        .route("/api/refusals", get(refusals))
        .route("/api/activity", get(activity))
        .route("/api/now", get(now))
        .route("/api/used", get(used))
        .route("/api/nodes/{name}/day", get(machine_day))
        .route("/api/people", get(people).post(onboard))
        .route("/api/people/{name}/link", post(person_link))
        .route("/api/people/{name}/offboard", post(offboard))
        .route("/api/tokens", post(add_token))
        .route("/api/tokens/{id}/device", axum::routing::put(set_device))
        .route("/api/tokens/{id}/revoke", post(revoke_token))
        .route("/api/tokens/{id}/rotate", post(rotate_token))
        .route("/api/accounts", post(add_account))
        .route("/api/accounts/{name}/revoke", post(revoke_account))
        .route("/api/policies", get(policies))
        .route("/api/policies/check", post(check_policy))
        .route("/api/policies/try", post(try_policy))
        .route("/api/policies/{id}", axum::routing::put(save_policy).delete(delete_policy))
        .layer(middleware::from_fn_with_state(admin.clone(), same_origin))
        .with_state(admin)
}

/// The certificate and key, as PEM files, for HTTPS.
pub struct Tls {
    pub cert: PathBuf,
    pub key: PathBuf,
}

fn tls_config(tls: &Tls) -> Result<rustls::ServerConfig> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let certs = CertificateDer::pem_file_iter(&tls.cert)
        .and_then(|i| i.collect::<Result<Vec<_>, _>>())
        .with_context(|| format!("reading {}", tls.cert.display()))?;
    let key = PrivateKeyDer::from_pem_file(&tls.key).with_context(|| format!("reading {}", tls.key.display()))?;
    let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("the admin certificate and key")?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(config)
}

/// Serves the page on `listener`, over HTTPS when `tls` is given. A renewed certificate is
/// taken within the hour, without a restart.
pub async fn serve(listener: TcpListener, admin: Arc<Admin>, tls: Option<Tls>) -> Result<()> {
    let app = router(admin).into_make_service();
    let Some(tls) = tls else {
        axum::serve(listener, app).await?;
        return Ok(());
    };
    let config = axum_server::tls_rustls::RustlsConfig::from_config(Arc::new(tls_config(&tls)?));
    let reload = config.clone();
    tokio::spawn(async move {
        let mut hourly = tokio::time::interval(Duration::from_secs(3600));
        hourly.tick().await;
        loop {
            hourly.tick().await;
            match tls_config(&tls) {
                Ok(c) => reload.reload_from_config(Arc::new(c)),
                Err(e) => tracing::warn!(error = %format!("{e:#}"), "the admin certificate was not reloaded"),
            }
        }
    });
    axum_server::from_tcp_rustls(listener.into_std()?, config).serve(app).await?;
    Ok(())
}
