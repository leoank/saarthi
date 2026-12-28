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
use axum::{Extension, Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use saarthi_proto::control::v2::{App, Grant, Invited, UsedBy, quota, used_by};
use saarthi_proto::event::v1::HealthSample;
use serde_json::{Value, json};
use sqlx::Row;
use tokio::net::TcpListener;
use webauthn_rs::prelude::*;

use crate::authz::Res;
use crate::control::projects::{Asked, NewRule, Of};
use crate::invites::{For, Wanted};
use crate::node_service::{Hub, now_ms};
use crate::people::{enrol, secret};
use crate::quotas::{Period, Stand, Whom};
use crate::tokens::hash;
use crate::who::Who;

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

/// Whom a link is for, by its code's hash, while it is good.
async fn enrols(a: &Admin, hash: &str) -> Result<String, ApiError> {
    let person: Option<String> =
        sqlx::query_scalar("SELECT person FROM enrolments WHERE hash = ?1 AND used_ms IS NULL AND expires_ms > ?2")
            .bind(hash)
            .bind(now_ms())
            .fetch_optional(&a.hub.db.pool)
            .await
            .map_err(ApiError::internal)?;
    person.ok_or_else(|| ApiError::new(StatusCode::GONE, "this link was used or has expired; ask an admin for another"))
}

/// As whom a link has one register, and at which hub: said before anything is made of it.
async fn enrol_whom(State(a): S, Json(body): Json<EnrolStart>) -> Answer {
    ok(json!({"person": enrols(&a, &hash(&body.code)).await?, "hub": a.hub.invites.name}))
}

async fn enrol_start(State(a): S, Json(body): Json<EnrolStart>) -> Answer {
    let h = hash(&body.code);
    let person = enrols(&a, &h).await?;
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

async fn me(State(a): S, Extension(who): Extension<Who>) -> Answer {
    let person = who.person();
    let passkeys: Vec<Value> = a
        .passkeys_of(person)
        .await?
        .into_iter()
        .map(|(id, _, _, created, used)| json!({"id": id, "created_ms": created, "last_used_ms": used}))
        .collect();
    let may = |action| a.hub.authz.allows(&who, action, Res::Hub, json!({}));
    ok(json!({
        "person": person,
        "passkeys": passkeys,
        "may": {
            "audit": may("ViewAudit"),
            "people": may("ManagePeople"),
            "tokens": may("ManageTokens"),
            "policies": may("ManagePolicies"),
            "own_clients": a.hub.authz.allows(&who, "ManageClients", Res::Person(person), json!({})),
        },
    }))
}

/// Removes a passkey: one's own, but never the last, or anyone's with `ManagePeople`.
async fn remove_passkey(State(a): S, Extension(who): Extension<Who>, UrlPath(id): UrlPath<String>) -> Answer {
    let person = who.person();
    let row = sqlx::query("SELECT person FROM passkeys WHERE id = ?1")
        .bind(&id)
        .fetch_optional(&a.hub.db.pool)
        .await
        .map_err(ApiError::internal)?;
    let Some(owner) = row.map(|r| r.get::<String, _>("person")) else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "no such passkey"));
    };
    if owner == person {
        if a.passkeys_of(person).await?.len() < 2 {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "this is your last passkey: add another before removing it",
            ));
        }
    } else {
        a.hub.authz.check(&who, "ManagePeople", Res::Hub, json!({}))?;
    }
    sqlx::query("DELETE FROM passkeys WHERE id = ?1")
        .bind(&id)
        .execute(&a.hub.db.pool)
        .await
        .map_err(ApiError::internal)?;
    // A passkey is removed as it was lost, too: what was invited on the page with it is over.
    a.hub.end_invites_of(&Who::Person(owner.clone())).await?;
    tracing::info!(%person, %owner, "passkey removed");
    ok(json!({}))
}

#[derive(serde::Deserialize)]
struct Page {
    #[serde(default)]
    before: i64,
}

/// The refusals the policies made, newest first (`ViewAudit`).
async fn refusals(State(a): S, Extension(who): Extension<Who>, Query(page): Query<Page>) -> Answer {
    a.hub.authz.check(&who, "ViewAudit", Res::Hub, json!({}))?;
    let rows = a.hub.db.refusals(page.before, 100).await.map_err(ApiError::internal)?;
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|(id, r)| {
            json!({"id": id, "time_ms": r.time_ms, "principal": r.principal, "action": r.action, "resource": r.resource, "reason": r.reason})
        })
        .collect();
    ok(json!({"refusals": rows}))
}

/// Finds who is signed in, before anything that is done for them.
async fn signed_in(State(a): S, mut request: Request, next: Next) -> Response {
    match a.person(request.headers()).await {
        Ok(person) => {
            request.extensions_mut().insert(Who::Person(person));
            next.run(request).await
        }
        Err(e) => e.into_response(),
    }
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

/// People and secrets (phase PHS-20261126-f3e51h item 20): everyone and every token to one
/// who may manage people or tokens; to anyone else, themselves, their own tokens and the accounts they may see.
async fn people(State(a): S, Extension(who): Extension<Who>) -> Answer {
    let person = who.person();
    let may = |action| a.hub.authz.allows(&who, action, Res::Hub, json!({}));
    let (people_, tokens_) = (may("ManagePeople"), may("ManageTokens"));
    let (mut people, mut tokens) = (crate::people::people(&a.hub).await?, crate::people::credentials(&a.hub).await?);
    let mut accounts = crate::accounts::list(&a.hub).await?;
    if !people_ {
        people.retain(|p| p.name == person);
    }
    if !tokens_ {
        tokens.retain(|t| t.person == person);
        accounts.retain(|x| x["name"].as_str().is_some_and(|name| a.hub.views_account(&who, name)));
    }
    let told = |by: String| crate::people::as_told(&a.hub, &who, by);
    for p in &mut people {
        (p.created_by, p.offboarded_by) = (told(std::mem::take(&mut p.created_by)), p.offboarded_by.take().map(told));
    }
    for t in &mut tokens {
        (t.created_by, t.revoked_by) = (told(std::mem::take(&mut t.created_by)), t.revoked_by.take().map(told));
    }
    let shared: HashMap<String, Vec<String>> =
        a.hub.accounts_for(&who).await?.into_iter().map(|a| (a.name, a.shared_with)).collect();
    for x in &mut accounts {
        x["shared_with"] = json!(x["name"].as_str().and_then(|name| shared.get(name)));
        for by in ["created_by", "revoked_by"] {
            if let Some(text) = x[by].as_str().map(str::to_string) {
                x[by] = told(text).into();
            }
        }
    }
    ok(json!({
        "people": people,
        "tokens": tokens,
        "accounts": accounts,
        "servers": a.hub.servers.names(),
        "secrets_key": a.hub.secrets_key.is_some(),
        "may": {
            "people": people_,
            "tokens": tokens_,
            "own_clients": a.hub.authz.allows(&who, "ManageClients", Res::Person(person), json!({})),
        },
    }))
}

#[derive(serde::Deserialize)]
struct Onboard {
    name: String,
    role: String,
}

/// Onboards a person and makes their first enrolment link.
async fn onboard(State(a): S, Extension(who): Extension<Who>, Json(body): Json<Onboard>) -> Answer {
    a.hub.authz.check(&who, "ManagePeople", Res::Hub, json!({}))?;
    crate::people::onboard(&a.hub, &body.name, &body.role, &who.principal().to_string()).await?;
    let (link, expires_ms) =
        enrol(&a.hub.db, &a.origin, &body.name, &who.principal().to_string()).await.map_err(ApiError::internal)?;
    ok(json!({"link": link, "expires_ms": expires_ms}))
}

/// Another enrolment link for a person, for a further device.
async fn person_link(State(a): S, Extension(who): Extension<Who>, UrlPath(name): UrlPath<String>) -> Answer {
    a.hub.authz.check(&who, "ManagePeople", Res::Hub, json!({}))?;
    let _changing = a.hub.changing.lock().await;
    if !a.hub.authz.is_person(&name) {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "no such person"));
    }
    let (link, expires_ms) =
        enrol(&a.hub.db, &a.origin, &name, &who.principal().to_string()).await.map_err(ApiError::internal)?;
    ok(json!({"link": link, "expires_ms": expires_ms}))
}

async fn offboard(State(a): S, Extension(who): Extension<Who>, UrlPath(name): UrlPath<String>) -> Answer {
    let person = who.person();
    a.hub.authz.check(&who, "ManagePeople", Res::Hub, json!({}))?;
    if name == person {
        return Err(ApiError::new(StatusCode::CONFLICT, "you cannot offboard yourself"));
    }
    crate::people::offboard(&a.hub, &name, &who.principal().to_string()).await?;
    ok(json!({}))
}

/// Who may change a token: a person's own clients are theirs (`ManageClients` on them);
/// anything else is `ManageTokens`.
fn may_change_token(a: &Admin, who: &Who, kind: crate::people::Kind, holder: &str) -> Result<(), ApiError> {
    match kind {
        crate::people::Kind::Client | crate::people::Kind::App => {
            a.hub.authz.check(who, "ManageClients", Res::Person(holder), json!({}))?
        }
        crate::people::Kind::Node => a.hub.authz.check(who, "ManageTokens", Res::Hub, json!({}))?,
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
async fn add_token(State(a): S, Extension(who): Extension<Who>, Json(body): Json<NewToken>) -> Answer {
    let kind = crate::people::Kind::parse(&body.kind)
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "a token is a client's or a node's"))?;
    may_change_token(&a, &who, kind, &body.person)?;
    let (id, token) = crate::people::add_token(
        &a.hub,
        kind,
        &body.name,
        &body.person,
        &body.app,
        &body.device,
        &who.principal().to_string(),
    )
    .await?;
    ok(json!({"id": id, "token": token}))
}

#[derive(serde::Deserialize)]
struct Device {
    device: String,
}

/// What a client is, said later.
async fn set_device(
    State(a): S,
    Extension(who): Extension<Who>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<Device>,
) -> Answer {
    let (kind, _, holder) = crate::people::token_owner(&a.hub.db, &id).await?;
    may_change_token(&a, &who, kind, &holder)?;
    crate::people::set_device(&a.hub, &id, &body.device).await?;
    ok(json!({}))
}

/// Revokes a credential, and with `invited` all that it invited; else it says what is left of that, by the ids.
async fn revoke_token(
    State(a): S,
    Extension(who): Extension<Who>,
    UrlPath(id): UrlPath<String>,
    Query(with): Query<WithInvited>,
) -> Answer {
    a.hub.may_revoke(&who, &id).await?;
    let left = crate::people::revoke_token(&a.hub, &id, with.invited, &who.recorded()).await?;
    ok(json!({"left": left}))
}

#[derive(serde::Deserialize)]
struct WithInvited {
    #[serde(default)]
    invited: bool,
}

/// An invite of a device or a machine (ADR-0109), as the page asks for it.
#[derive(serde::Deserialize)]
struct NewInvite {
    kind: String,
    person: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    device: String,
    #[serde(default)]
    replace: bool,
    #[serde(default)]
    minutes: u32,
    #[serde(default)]
    tailnet: bool,
    #[serde(default)]
    address: String,
    /// An app's.
    #[serde(default)]
    grant: Granted,
}

/// What an app may, as the page has it: machines, profiles and accounts by name.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Granted {
    nodes: Vec<String>,
    profiles: Vec<String>,
    accounts: Vec<String>,
    terminal: bool,
    bounds: bool,
    extras: bool,
    own_node: bool,
}

impl From<Granted> for Grant {
    fn from(g: Granted) -> Self {
        let Granted { nodes, profiles, accounts, terminal, bounds, extras, own_node } = g;
        Self { nodes, profiles, accounts, terminal, bounds, extras, own_node }
    }
}

impl From<Grant> for Granted {
    fn from(g: Grant) -> Self {
        let Grant { nodes, profiles, accounts, terminal, bounds, extras, own_node } = g;
        Self { nodes, profiles, accounts, terminal, bounds, extras, own_node }
    }
}

fn app_json(a: App) -> Value {
    json!({
        "id": a.id, "name": a.name, "person": a.person, "grant": a.grant.map(Granted::from), "lost": a.lost,
        "created_ms": a.created_ms, "ended_ms": a.ended_ms, "credential": a.credential, "granted_ms": a.granted_ms,
        "granted_by": a.granted_by,
    })
}

/// The apps that the person may see, each with its grant.
async fn apps(State(a): S, Extension(who): Extension<Who>) -> Answer {
    ok(json!({"apps": a.hub.apps_for(&who).await?.into_iter().map(app_json).collect::<Vec<_>>()}))
}

/// Another grant for one, from its next call.
async fn set_grant(
    State(a): S,
    Extension(who): Extension<Who>,
    UrlPath(id): UrlPath<String>,
    Json(g): Json<Granted>,
) -> Answer {
    ok(app_json(a.hub.set_grant(&who, &id, &g.into()).await?))
}

/// Makes one: its link is in the answer this once.
async fn invite(State(a): S, Extension(who): Extension<Who>, Json(i): Json<NewInvite>) -> Answer {
    let kind = match i.kind.as_str() {
        "client" => For::Client,
        "machine" => For::Machine,
        "app" => For::App,
        _ => return Err(ApiError::new(StatusCode::BAD_REQUEST, "an invite is a client's, a machine's or an app's")),
    };
    let minutes = i.minutes;
    let NewInvite { person, name, device, replace, tailnet, address, grant, .. } = i;
    let for_ms = i64::from(minutes) * 60_000;
    let grant = grant.into();
    let made = a
        .hub
        .make_invite(&who, Wanted { kind, person, name, device, replace, for_ms, tailnet, address, grant })
        .await?;
    // An app's link goes to a program, and nobody's camera.
    let qr = if kind == For::App { Value::Null } else { qr(&made.link)? };
    ok(json!({"id": made.id, "link": made.link, "expires_ms": made.expires_ms, "now_ms": now_ms(), "qr": qr}))
}

/// A text as a QR code, for the page to draw: how many squares a side has, and the dark ones as a path.
fn qr(text: &str) -> Result<Value, ApiError> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L).map_err(ApiError::internal)?;
    let side = code.width();
    let dark = code.to_colors().into_iter().enumerate().filter(|(_, c)| *c == qrcode::Color::Dark);
    let path: String = dark.map(|(i, _)| format!("M{} {}h1v1h-1z", i % side, i / side)).collect();
    Ok(json!({"side": side, "path": path}))
}

async fn invites(State(a): S, Extension(who): Extension<Who>) -> Answer {
    let state = |i: &Invited| i.state().as_str_name().trim_start_matches("STATE_").to_lowercase();
    let invite = |i: Invited| {
        json!({
            "id": i.id, "kind": i.kind, "person": i.person, "name": i.name, "replaces": i.replaces, "by": i.by,
            "by_credential": i.by_credential, "created_ms": i.created_ms, "expires_ms": i.expires_ms, "state": state(&i),
            "taken_ms": i.taken_ms, "taken_as": i.taken_as, "taken_from": i.taken_from, "credentials": i.credentials,
            "grant": i.grant.map(Granted::from),
        })
    };
    let all: Vec<Value> = a.hub.invites_for(&who).await?.into_iter().map(invite).collect();
    ok(json!({
        "now_ms": now_ms(), "invites": all, "address": a.hub.invites.address, "tailnet": a.hub.invites.authkey.is_some(),
    }))
}

async fn withdraw(State(a): S, Extension(who): Extension<Who>, UrlPath(id): UrlPath<String>) -> Answer {
    a.hub.withdraw_invite(&who, &id).await?;
    ok(json!({}))
}

/// A new token in place of one, which is revoked; shown in the answer this once.
async fn rotate_token(State(a): S, Extension(who): Extension<Who>, UrlPath(id): UrlPath<String>) -> Answer {
    let (kind, _, holder) = crate::people::token_owner(&a.hub.db, &id).await?;
    may_change_token(&a, &who, kind, &holder)?;
    let (id, token) = crate::people::rotate_token(&a.hub, &id, &who.principal().to_string()).await?;
    ok(json!({"id": id, "token": token}))
}

#[derive(serde::Deserialize)]
struct NewAccount {
    name: String,
    /// Empty for Anthropic.
    #[serde(default)]
    provider: String,
    token: String,
    person: String,
}

async fn add_account(State(a): S, Extension(who): Extension<Who>, Json(body): Json<NewAccount>) -> Answer {
    a.hub.authz.check(&who, "ManageTokens", Res::Hub, json!({}))?;
    crate::accounts::add(&a.hub, &body.name, &body.provider, &body.token, &body.person, &who.principal().to_string())
        .await?;
    ok(json!({}))
}

#[derive(serde::Deserialize)]
struct Share {
    person: String,
    #[serde(default)]
    ends: bool,
}

/// Lets another person's sessions run under an account, or no more.
async fn share_account(
    State(a): S,
    Extension(who): Extension<Who>,
    UrlPath(name): UrlPath<String>,
    Json(s): Json<Share>,
) -> Answer {
    a.hub.share_account(&who, &name, &s.person, s.ends).await?;
    ok(json!({}))
}

async fn revoke_account(State(a): S, Extension(who): Extension<Who>, UrlPath(name): UrlPath<String>) -> Answer {
    a.hub.authz.check(&who, "ManageTokens", Res::Hub, json!({}))?;
    crate::accounts::revoke(&a.hub, &name, &who.principal().to_string()).await?;
    ok(json!({}))
}

/// Who may see the policies: one who may manage them, or read the audit.
fn may_view_policies(a: &Admin, who: &Who) -> Result<bool, ApiError> {
    let may = |action| a.hub.authz.allows(who, action, Res::Hub, json!({}));
    let edit = may("ManagePolicies");
    if !edit && !may("ViewAudit") {
        a.hub.authz.check(who, "ManagePolicies", Res::Hub, json!({}))?;
    }
    Ok(edit)
}

/// The policies (phase PHS-20261126-f3e51h item 21): the bootstrap set and where it is read
/// from, the stored ones with who set them, and what the page offers for trying a request
/// (the schema's actions, and the entities the hub knows, by type).
async fn policies(State(a): S, Extension(who): Extension<Who>) -> Answer {
    let person = who.person();
    let edit = may_view_policies(&a, &who)?;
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
        "always": crate::authz::ALWAYS,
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
async fn check_policy(State(a): S, Extension(who): Extension<Who>, Json(d): Json<Draft>) -> Answer {
    may_view_policies(&a, &who)?;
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
async fn try_policy(State(a): S, Extension(who): Extension<Who>, Json(r): Json<TryRequest>) -> Answer {
    may_view_policies(&a, &who)?;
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
    Extension(who): Extension<Who>,
    UrlPath(id): UrlPath<String>,
    Json(p): Json<PolicyText>,
) -> Answer {
    a.hub.authz.check(&who, "ManagePolicies", Res::Hub, json!({}))?;
    a.hub.store_policy(&id, &p.text, &who.principal().to_string()).await?;
    ok(json!({}))
}

async fn delete_policy(State(a): S, Extension(who): Extension<Who>, UrlPath(id): UrlPath<String>) -> Answer {
    a.hub.authz.check(&who, "ManagePolicies", Res::Hub, json!({}))?;
    a.hub.remove_policy(&id, &who.principal().to_string()).await?;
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
async fn activity(State(a): S, Extension(who): Extension<Who>) -> Answer {
    a.hub.authz.check(&who, "ViewAudit", Res::Hub, json!({}))?;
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
        let samples = match a.hub.authz.allows(&who, "GetHealth", Res::Node(&node.id), json!({})) {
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
async fn now(State(a): S, Extension(who): Extension<Who>) -> Answer {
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
    let mut accounts: HashMap<String, Value> = a.hub.accounts_of(&who).await?.into_iter().map(account).collect();
    for (name, account) in &mut accounts {
        account["may_set_quotas"] = a.hub.sets_quotas(&who, name).into();
        account["may_share"] = a.hub.authz.allows(&who, "ShareAccount", Res::Account(name), json!({})).into();
        // Of another's, to use as well: nothing of it is this person's to change, nor whose else it is to know.
        account["shared"] = (!a.hub.authz.knows_all(&who, name)).into();
        account["under"] = json!({});
    }
    // How many sessions run for whom, to whoever hears with whom it is shared.
    for (name, person, n) in a.hub.under_accounts().await? {
        if let Some(account) = accounts.get_mut(&name).filter(|x| x["shared"] == false) {
            account["under"][person] = n.into();
        }
    }
    let quotas: Vec<Value> = a.hub.quotas_for(&who).await?.iter().map(|(s, yours)| quota(s, *yours)).collect();
    let project = |p: used_by::Project| json!({"name": p.name, "used": p.used});
    let window = |w: UsedBy| {
        json!({
            "account": w.account, "week": w.period() == quota::Period::SevenDays, "used": w.used,
            "projects": w.projects.into_iter().map(project).collect::<Vec<_>>(), "elsewhere": w.elsewhere,
            "unknown": w.unknown, "others": w.others,
            "people": w.people.into_iter().map(|p| json!({"name": p.name, "used": p.used})).collect::<Vec<_>>(),
        })
    };
    let windows: Vec<Value> = a.hub.windows_for(&who).await?.into_iter().map(window).collect();
    // Of the accounts whose quotas this person sees.
    let mut unread: HashMap<String, u32> = a.hub.quotas.unread().into_iter().collect();
    unread.retain(|name, _| a.hub.authz.knows_all(&who, name) && quotas.iter().any(|q| q["account"] == **name));
    let running = a.hub.running(&who).await?;
    let mut linked = Vec::new();
    for node in a.hub.nodes_for(&who).await? {
        if a.hub.live.offers(&node.id).await.is_some() {
            linked.push(node.name);
        }
    }
    ok(json!({
        "now_ms": now_ms(), "accounts": accounts, "running": running, "linked": linked, "quotas": quotas, "windows": windows, "unread": unread,
    }))
}

/// A quota and how it stands, for the page.
fn quota(s: &Stand, yours: f64) -> Value {
    let q = &s.quota;
    let (label, value, client, person) = match &q.whom {
        Whom::Label(key, value) => (key.as_str(), value.as_deref(), "", ""),
        Whom::Client(name) => ("", None, name.as_str(), ""),
        Whom::Person(name) => ("", None, "", name.as_str()),
    };
    json!({
        "id": q.id, "account": q.account, "label": label, "value": value, "client": client, "person": person, "yours": yours, "period": q.period.name(),
        "most": q.most, "zone": q.zone, "warns": q.warns, "used": s.used, "until_ms": s.until_ms,
    })
}

#[derive(serde::Deserialize)]
struct NewQuota {
    #[serde(default)]
    id: String,
    account: String,
    /// A label, and its value or none for the sessions without one; or a client; or a person.
    #[serde(default)]
    label: String,
    value: Option<String>,
    #[serde(default)]
    client: String,
    #[serde(default)]
    person: String,
    period: String,
    most: f64,
    #[serde(default)]
    zone: String,
    #[serde(default)]
    warns: bool,
}

async fn set_quota(State(a): S, Extension(who): Extension<Who>, Json(q): Json<NewQuota>) -> Answer {
    let bad = |why: &str| ApiError::new(StatusCode::BAD_REQUEST, why);
    let set = crate::quotas::Quota {
        id: q.id,
        account: q.account,
        whom: match (q.label.is_empty(), q.person.is_empty()) {
            (false, _) => Whom::Label(q.label, q.value),
            (true, false) => Whom::Person(q.person),
            (true, true) => Whom::Client(q.client),
        },
        period: Period::parse(&q.period).ok_or_else(|| bad("a quota has a period"))?,
        most: q.most,
        zone: if q.zone.is_empty() { "UTC".into() } else { q.zone },
        warns: q.warns,
        set_by: String::new(),
        set_ms: 0,
    };
    let id = a.hub.set_quota(&who, set).await?.quota.id;
    let now = a.hub.quotas_for(&who).await?.into_iter().find(|(s, _)| s.quota.id == id);
    ok(now.map_or(Value::Null, |(s, yours)| quota(&s, yours)))
}

async fn remove_quota(State(a): S, Extension(who): Extension<Who>, UrlPath(id): UrlPath<String>) -> Answer {
    a.hub.remove_quota(&who, &id).await?;
    ok(json!({}))
}

/// What the sessions that a person sees belong to, the latest first: whom a quota may be for.
async fn projects(State(a): S, Extension(who): Extension<Who>) -> Answer {
    let all = a.hub.label_values(&who, "project").await?;
    ok(json!({"projects": all.into_iter().map(|v| v.value).collect::<Vec<_>>()}))
}

/// What a person's sessions were for, and the rules that say it.
async fn work(State(a): S, Extension(who): Extension<Who>) -> Answer {
    ok(a.hub.projects_of(&who).await?)
}

async fn work_sessions(State(a): S, Extension(who): Extension<Who>, Query(asked): Query<Asked>) -> Answer {
    ok(a.hub.sessions_in(&who, asked).await?)
}

async fn set_rule(State(a): S, Extension(who): Extension<Who>, Json(rule): Json<NewRule>) -> Answer {
    ok(a.hub.file_by(&who, rule).await?)
}

async fn remove_rule(State(a): S, Extension(who): Extension<Who>, Json(of): Json<Of>) -> Answer {
    ok(a.hub.file_no_more_by(&who, of).await?)
}

#[derive(serde::Deserialize)]
struct Move {
    sessions: Vec<String>,
    /// None to have them of no project.
    project: Option<String>,
}

async fn move_sessions(State(a): S, Extension(who): Extension<Who>, Json(m): Json<Move>) -> Answer {
    a.hub.file(&who, &m.sessions, m.project).await?;
    ok(json!({}))
}

/// What was used in the last thirty days, as far as the person may see the sessions, by account, person, machine and
/// client: asked for once the page stands, and seldom again.
async fn used(State(a): S, Extension(who): Extension<Who>) -> Answer {
    let now = now_ms();
    let mut all = a.hub.answered(&who, now - crate::stats::DAYS as i64 * 86_400_000).await?;
    all["now_ms"] = json!(now);
    all["used"] = json!(a.hub.uses_for(&who, now).await?);
    ok(all)
}

/// A machine's last day, when its row opens.
async fn machine_day(State(a): S, Extension(who): Extension<Who>, UrlPath(name): UrlPath<String>) -> Answer {
    ok(a.hub.day_of(&who, &name, now_ms()).await?)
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
    // Whoever adds a call adds it here: before each of these it is found who is signed in, and nobody else comes to it.
    let inside = Router::new()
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
        .route("/api/invites", get(invites).post(invite))
        .route("/api/invites/{id}/withdraw", post(withdraw))
        .route("/api/apps", get(apps))
        .route("/api/apps/{id}/grant", axum::routing::put(set_grant))
        .route("/api/accounts", post(add_account))
        .route("/api/accounts/{name}/share", post(share_account))
        .route("/api/accounts/{name}/revoke", post(revoke_account))
        .route("/api/quotas", post(set_quota))
        .route("/api/quotas/{id}", delete(remove_quota))
        .route("/api/projects", get(projects))
        .route("/api/work", get(work))
        .route("/api/work/sessions", get(work_sessions))
        .route("/api/work/move", post(move_sessions))
        .route("/api/rules", post(set_rule))
        .route("/api/rules/remove", post(remove_rule))
        .route("/api/policies", get(policies))
        .route("/api/policies/check", post(check_policy))
        .route("/api/policies/try", post(try_policy))
        .route("/api/policies/{id}", axum::routing::put(save_policy).delete(delete_policy))
        .route_layer(middleware::from_fn_with_state(admin.clone(), signed_in));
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
        .route("/api/enrol/whom", post(enrol_whom))
        .route("/api/enrol/start", post(enrol_start))
        .route("/api/enrol/finish", post(enrol_finish))
        .route("/api/signin/start", post(signin_start))
        .route("/api/signin/finish", post(signin_finish))
        .route("/api/signout", post(signout))
        .merge(inside)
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
