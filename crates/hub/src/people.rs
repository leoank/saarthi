//! People and secrets (ADR-0082, phase PHS-20261126-f3e51h item 20): onboarding and
//! offboarding people, client and node tokens added, revoked and rotated from the admin
//! page and kept as hashes, and Claude tokens added there kept sealed under the key in
//! `--secrets-key-file`. The token files bootstrap the hub: their lines are listed, and a
//! revocation of one holds while the line stays.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde_json::{Value, json};
use sqlx::Row;
use tonic::Status;

use crate::authz::OWNER;
use crate::claude_tokens::{ClaudeTokens, fingerprint, valid_name};
use crate::db::Db;
use crate::node_service::{Hub, now_ms};
use crate::tokens::{Holder, Tokens, hash};

pub const ROLES: [&str; 3] = ["admin", "member", "monitor"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Client,
    Node,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "client" => Some(Self::Client),
            "node" => Some(Self::Node),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Node => "node",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Client => "sc_",
            Self::Node => "sn_",
        }
    }
}

/// A new token: 32 random bytes, base64url, after a prefix naming its kind.
pub fn mint(kind: Kind) -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system's random source");
    format!("{}{}", kind.prefix(), URL_SAFE_NO_PAD.encode(bytes))
}

/// The key Claude tokens added from the admin page are sealed under: 32 bytes, written in
/// the file as 64 hex digits (`openssl rand -hex 32`) or as base64.
pub struct SecretsKey(XChaCha20Poly1305);

impl SecretsKey {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(text.trim()).with_context(|| format!("{}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self> {
        let bytes = if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
            (0..32).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16)).collect::<Result<Vec<u8>, _>>()?
        } else {
            STANDARD.decode(text).or_else(|_| URL_SAFE_NO_PAD.decode(text)).map_err(|_| anyhow!("not hex or base64"))?
        };
        if bytes.len() != 32 {
            bail!("the key is {} bytes, not 32", bytes.len());
        }
        Ok(Self(XChaCha20Poly1305::new_from_slice(&bytes).map_err(|_| anyhow!("a bad key"))?))
    }

    /// `token` sealed under a fresh nonce with `name` as associated data: (nonce, sealed).
    pub fn seal(&self, name: &str, token: &str) -> (Vec<u8>, Vec<u8>) {
        let mut nonce = [0u8; 24];
        getrandom::fill(&mut nonce).expect("the system's random source");
        let sealed = self
            .0
            .encrypt(&XNonce::from(nonce), Payload { msg: token.as_bytes(), aad: name.as_bytes() })
            .expect("sealing cannot fail");
        (nonce.to_vec(), sealed)
    }

    pub fn open(&self, name: &str, nonce: &[u8], sealed: &[u8]) -> Result<String> {
        let nonce: [u8; 24] = nonce.try_into().map_err(|_| anyhow!("a bad nonce"))?;
        let plain = self
            .0
            .decrypt(&XNonce::from(nonce), Payload { msg: sealed, aad: name.as_bytes() })
            .map_err(|_| anyhow!("{name} does not open under this key"))?;
        Ok(String::from_utf8(plain)?)
    }
}

// Never print the key.
impl std::fmt::Debug for SecretsKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretsKey")
    }
}

/// At start: the token file's lines recorded as bootstrap rows (a line gone from the file
/// takes its row with it), the revoked ones taken away, and the tokens added from the page
/// put beside them. Each holder is told to the authorization entities.
pub async fn load_tokens(db: &Db, kind: Kind, tokens: &Tokens, authz: &crate::authz::Authz) -> Result<()> {
    let now = now_ms();
    let lines = tokens.holders();
    let revoked: Vec<String> =
        sqlx::query_scalar("SELECT hash FROM tokens WHERE kind = ?1 AND bootstrap = 1 AND revoked_ms IS NOT NULL")
            .bind(kind.as_str())
            .fetch_all(&db.pool)
            .await?;
    let mut tx = db.pool.begin().await?;
    let hashes: Vec<&str> = lines.iter().map(|(h, _)| h.as_str()).collect();
    let gone: Vec<String> = sqlx::query_scalar("SELECT hash FROM tokens WHERE kind = ?1 AND bootstrap = 1")
        .bind(kind.as_str())
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .filter(|h: &String| !hashes.contains(&h.as_str()))
        .collect();
    for h in &gone {
        sqlx::query("DELETE FROM tokens WHERE hash = ?1").bind(h).execute(&mut *tx).await?;
    }
    for (h, holder) in &lines {
        sqlx::query(
            "INSERT INTO tokens (id, kind, name, person, app, hash, bootstrap, created_ms, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, 'the token file')
             ON CONFLICT (hash) DO UPDATE SET name = excluded.name, app = excluded.app",
        )
        .bind(&holder.id)
        .bind(kind.as_str())
        .bind(&holder.name)
        .bind(&holder.person)
        .bind(&holder.app)
        .bind(h)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    for (h, holder) in &lines {
        if revoked.contains(h) {
            tokens.remove(&holder.id);
        }
    }
    let added = sqlx::query(
        "SELECT id, name, person, app, hash FROM tokens WHERE kind = ?1 AND bootstrap = 0 AND revoked_ms IS NULL",
    )
    .bind(kind.as_str())
    .fetch_all(&db.pool)
    .await?;
    for r in added {
        tokens.insert(
            r.get("hash"),
            Holder { id: r.get("id"), name: r.get("name"), person: r.get("person"), app: r.get("app") },
        );
    }
    for (_, holder) in tokens.holders() {
        match kind {
            Kind::Client => authz.set_client(&holder.name, &holder.person)?,
            Kind::Node => authz.own_node(&holder.name, &holder.person),
        }
    }
    Ok(())
}

/// At start: the people onboarded, in their roles, and those offboarded, in none.
pub async fn load_people(db: &Db, authz: &crate::authz::Authz) -> Result<()> {
    for r in sqlx::query("SELECT name, role, offboarded_ms FROM people").fetch_all(&db.pool).await? {
        let name: String = r.get("name");
        if r.get::<Option<i64>, _>("offboarded_ms").is_some() {
            authz.retire_person(&name)?;
        } else {
            authz.set_person(&name, &r.get::<String, _>("role"))?;
        }
    }
    Ok(())
}

/// At start: the Claude-token file's tokens revoked from the page taken away (while the file
/// still has the same token under the name), and those added from the page opened with the
/// key and put beside them. Without the key those are left out, and said so.
pub async fn load_claude(
    db: &Db,
    claude: &ClaudeTokens,
    key: Option<&SecretsKey>,
    authz: &crate::authz::Authz,
) -> Result<()> {
    let file: std::collections::HashMap<String, String> = claude.fingerprints().into_iter().collect();
    for r in sqlx::query("SELECT name, person, bootstrap, fingerprint, nonce, sealed, revoked_ms FROM claude_secrets")
        .fetch_all(&db.pool)
        .await?
    {
        let name: String = r.get("name");
        let revoked = r.get::<Option<i64>, _>("revoked_ms").is_some();
        if r.get::<i64, _>("bootstrap") == 1 {
            if revoked && file.get(&name) == Some(&r.get::<String, _>("fingerprint")) {
                claude.remove(&name);
            }
            continue;
        }
        if revoked || file.contains_key(&name) {
            continue;
        }
        let Some(key) = key else {
            tracing::warn!(%name, "a Claude token added from the admin page is left out: the hub has no --secrets-key-file");
            continue;
        };
        match key.open(&name, r.get("nonce"), r.get("sealed")) {
            Ok(token) => {
                claude.insert(&name, &token);
                authz.set_account_of(&name, &r.get::<String, _>("person"))?;
            }
            Err(e) => {
                tracing::error!(%name, error = %format!("{e:#}"), "a Claude token added from the admin page is left out")
            }
        }
    }
    Ok(())
}

fn conflict(m: impl Into<String>) -> Status {
    Status::already_exists(m.into())
}

fn internal(e: impl std::fmt::Display) -> Status {
    tracing::warn!(error = %e, "people and secrets");
    Status::internal("the hub could not change its record")
}

/// A person the hub knows and who still holds anything: the owner, or one onboarded and not
/// offboarded.
async fn active_person(db: &Db, name: &str) -> Result<bool, Status> {
    if name == OWNER {
        return Ok(true);
    }
    let row = sqlx::query("SELECT 1 FROM people WHERE name = ?1 AND offboarded_ms IS NULL")
        .bind(name)
        .fetch_optional(&db.pool)
        .await
        .map_err(internal)?;
    Ok(row.is_some())
}

/// Onboards a person in a role; one offboarded comes back.
pub async fn onboard(hub: &Hub, name: &str, role: &str, by: &str) -> Result<(), Status> {
    if !valid_name(name) {
        return Err(Status::invalid_argument("a name is letters, digits, - and _ only"));
    }
    if !ROLES.contains(&role) {
        return Err(Status::invalid_argument("the role is admin, member or monitor"));
    }
    if active_person(&hub.db, name).await? {
        return Err(conflict(format!("{name} is already a person here")));
    }
    sqlx::query(
        "INSERT INTO people (name, role, created_ms, created_by) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (name) DO UPDATE SET role = excluded.role, created_ms = excluded.created_ms,
           created_by = excluded.created_by, offboarded_ms = NULL, offboarded_by = NULL",
    )
    .bind(name)
    .bind(role)
    .bind(now_ms())
    .bind(by)
    .execute(&hub.db.pool)
    .await
    .map_err(internal)?;
    hub.authz.set_person(name, role).map_err(internal)?;
    Ok(())
}

/// Offboards a person: every token they hold revoked (their open streams closed), their
/// Claude accounts no longer relayed, their passkeys, sign-ins and unused links gone. Their
/// sessions stay in history under them. The owner cannot be offboarded.
pub async fn offboard(hub: &Hub, name: &str, by: &str) -> Result<(), Status> {
    if name == OWNER {
        return Err(Status::failed_precondition("the owner cannot be offboarded"));
    }
    if !active_person(&hub.db, name).await? {
        return Err(Status::not_found(format!("no person {name}")));
    }
    let now = now_ms();
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM tokens WHERE person = ?1 AND revoked_ms IS NULL")
        .bind(name)
        .fetch_all(&hub.db.pool)
        .await
        .map_err(internal)?;
    let accounts: Vec<String> =
        sqlx::query_scalar("SELECT name FROM claude_secrets WHERE person = ?1 AND revoked_ms IS NULL")
            .bind(name)
            .fetch_all(&hub.db.pool)
            .await
            .map_err(internal)?;
    let mut tx = hub.db.pool.begin().await.map_err(internal)?;
    for q in [
        "UPDATE tokens SET revoked_ms = ?2, revoked_by = ?3 WHERE person = ?1 AND revoked_ms IS NULL",
        "UPDATE claude_secrets SET revoked_ms = ?2, revoked_by = ?3, nonce = x'', sealed = x'' WHERE person = ?1 AND revoked_ms IS NULL",
        "UPDATE people SET offboarded_ms = ?2, offboarded_by = ?3 WHERE name = ?1",
    ] {
        sqlx::query(q).bind(name).bind(now).bind(by).execute(&mut *tx).await.map_err(internal)?;
    }
    for q in [
        "DELETE FROM passkeys WHERE person = ?1",
        "DELETE FROM admin_sessions WHERE person = ?1",
        "DELETE FROM enrolments WHERE person = ?1",
    ] {
        sqlx::query(q).bind(name).execute(&mut *tx).await.map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    for id in &ids {
        hub.client_tokens.remove(id);
        hub.node_tokens.remove(id);
        hub.activity.revoke(id);
    }
    for a in &accounts {
        hub.claude_tokens.remove(a);
    }
    hub.authz.retire_person(name).map_err(internal)?;
    tracing::info!(person = %name, %by, tokens = ids.len(), accounts = accounts.len(), "person offboarded");
    Ok(())
}

fn tokens_of(hub: &Hub, kind: Kind) -> &Tokens {
    match kind {
        Kind::Client => &hub.client_tokens,
        Kind::Node => &hub.node_tokens,
    }
}

/// A new client or node token for a person (a node's may be in one of their apps): the
/// token, shown this once, and its row's id. The name must not be held already.
pub async fn add_token(
    hub: &Hub,
    kind: Kind,
    name: &str,
    person: &str,
    app: &str,
    device: &str,
    by: &str,
) -> Result<(String, String), Status> {
    if !valid_name(name) {
        return Err(Status::invalid_argument("a name is letters, digits, - and _ only"));
    }
    if kind == Kind::Client && !app.is_empty() {
        return Err(Status::invalid_argument("only a node is in an app"));
    }
    check_device(kind, device)?;
    if !active_person(&hub.db, person).await? {
        return Err(Status::not_found(format!("no person {person}")));
    }
    let tokens = tokens_of(hub, kind);
    if tokens.names().iter().any(|n| n == name) {
        return Err(conflict(format!("a {} named {name} has a token: rotate or revoke it", kind.as_str())));
    }
    if !app.is_empty() && !hub.client_tokens.names().iter().any(|n| n == app) {
        return Err(Status::not_found(format!("no client {app} for the node to be in")));
    }
    issue(hub, kind, name, person, app, device, by).await
}

/// What a client may be said to be; the empty one is not said.
fn check_device(kind: Kind, device: &str) -> Result<(), Status> {
    match device {
        "" => Ok(()),
        "phone" | "terminal" | "web" | "app" if kind == Kind::Client => Ok(()),
        _ => Err(Status::invalid_argument("a client is a phone, a terminal, a web page (web) or an app")),
    }
}

/// Says what a client is, for its badge on the admin page. A rotated token keeps it.
pub async fn set_device(hub: &Hub, id: &str, device: &str) -> Result<(), Status> {
    let (kind, ..) = live_token(&hub.db, id).await?;
    check_device(kind, device)?;
    sqlx::query("UPDATE tokens SET device = ?2 WHERE id = ?1")
        .bind(id)
        .bind(device)
        .execute(&hub.db.pool)
        .await
        .map_err(internal)?;
    Ok(())
}

async fn issue(
    hub: &Hub,
    kind: Kind,
    name: &str,
    person: &str,
    app: &str,
    device: &str,
    by: &str,
) -> Result<(String, String), Status> {
    let token = mint(kind);
    let h = hash(&token);
    let id = uuid::Uuid::new_v4().simple().to_string();
    sqlx::query(
        "INSERT INTO tokens (id, kind, name, person, app, hash, bootstrap, created_ms, created_by, device)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9)",
    )
    .bind(&id)
    .bind(kind.as_str())
    .bind(name)
    .bind(person)
    .bind(app)
    .bind(&h)
    .bind(now_ms())
    .bind(by)
    .bind(device)
    .execute(&hub.db.pool)
    .await
    .map_err(internal)?;
    let holder = Holder { id: id.clone(), name: name.to_string(), person: person.to_string(), app: app.to_string() };
    match kind {
        Kind::Client => hub.authz.set_client(name, person).map_err(internal)?,
        Kind::Node => hub.authz.own_node(name, person),
    }
    tokens_of(hub, kind).insert(h, holder);
    tracing::info!(kind = kind.as_str(), %name, %person, %by, "token added");
    Ok((id, token))
}

/// A token's row: its kind, name, person and app, if it is not revoked.
async fn live_token(db: &Db, id: &str) -> Result<(Kind, String, String, String), Status> {
    let row = sqlx::query("SELECT kind, name, person, app FROM tokens WHERE id = ?1 AND revoked_ms IS NULL")
        .bind(id)
        .fetch_optional(&db.pool)
        .await
        .map_err(internal)?
        .ok_or_else(|| Status::not_found("no such token, or it is revoked"))?;
    let kind = Kind::parse(&row.get::<String, _>("kind")).ok_or_else(|| internal("a token of no kind"))?;
    Ok((kind, row.get("name"), row.get("person"), row.get("app")))
}

/// Who a token's row is: (kind, name, person), revoked or not, for checking who may act on it.
pub async fn token_owner(db: &Db, id: &str) -> Result<(Kind, String, String), Status> {
    let row = sqlx::query("SELECT kind, name, person FROM tokens WHERE id = ?1")
        .bind(id)
        .fetch_optional(&db.pool)
        .await
        .map_err(internal)?
        .ok_or_else(|| Status::not_found("no such token"))?;
    let kind = Kind::parse(&row.get::<String, _>("kind")).ok_or_else(|| internal("a token of no kind"))?;
    Ok((kind, row.get("name"), row.get("person")))
}

/// Revokes a token: its next call fails, and what it has open (a watch, a node's link)
/// closes now. A token-file line's revocation holds while the line stays.
pub async fn revoke_token(hub: &Hub, id: &str, by: &str) -> Result<(), Status> {
    let (kind, name, ..) = live_token(&hub.db, id).await?;
    sqlx::query("UPDATE tokens SET revoked_ms = ?2, revoked_by = ?3 WHERE id = ?1")
        .bind(id)
        .bind(now_ms())
        .bind(by)
        .execute(&hub.db.pool)
        .await
        .map_err(internal)?;
    tokens_of(hub, kind).remove(id);
    hub.activity.revoke(id);
    tracing::info!(kind = kind.as_str(), %name, %by, "token revoked");
    Ok(())
}

/// A new token for the same name and person in place of this one, which is revoked.
pub async fn rotate_token(hub: &Hub, id: &str, by: &str) -> Result<(String, String), Status> {
    let (kind, name, person, app) = live_token(&hub.db, id).await?;
    let device: String = sqlx::query_scalar("SELECT device FROM tokens WHERE id = ?1")
        .bind(id)
        .fetch_one(&hub.db.pool)
        .await
        .map_err(internal)?;
    revoke_token(hub, id, by).await?;
    issue(hub, kind, &name, &person, &app, &device, by).await
}

/// A Claude token added from the page, sealed, for a person; needs the key.
pub async fn add_claude(hub: &Hub, name: &str, token: &str, person: &str, by: &str) -> Result<(), Status> {
    let Some(key) = &hub.secrets_key else {
        return Err(Status::failed_precondition("the hub has no --secrets-key-file to keep Claude tokens under"));
    };
    if !valid_name(name) {
        return Err(Status::invalid_argument("a name is letters, digits, - and _ only"));
    }
    let token = token.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return Err(Status::invalid_argument("paste the token `claude setup-token` printed"));
    }
    if !active_person(&hub.db, person).await? {
        return Err(Status::not_found(format!("no person {person}")));
    }
    if hub.claude_tokens.get(name).is_some() {
        return Err(conflict(format!("the hub has a Claude token named {name}")));
    }
    let (nonce, sealed) = key.seal(name, token);
    let print = fingerprint(token);
    let now = now_ms();
    sqlx::query(
        "INSERT INTO claude_secrets (name, person, bootstrap, fingerprint, nonce, sealed, created_ms, created_by)
         VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (name) DO UPDATE SET person = excluded.person, bootstrap = 0, fingerprint = excluded.fingerprint,
           nonce = excluded.nonce, sealed = excluded.sealed, created_ms = excluded.created_ms,
           created_by = excluded.created_by, revoked_ms = NULL, revoked_by = NULL",
    )
    .bind(name)
    .bind(person)
    .bind(&print)
    .bind(nonce)
    .bind(sealed)
    .bind(now)
    .bind(by)
    .execute(&hub.db.pool)
    .await
    .map_err(internal)?;
    hub.db.sync_claude_tokens(&[(name.to_string(), print)], now).await.map_err(internal)?;
    hub.claude_tokens.insert(name, token);
    hub.authz.set_account_of(name, person).map_err(internal)?;
    tracing::info!(%name, %person, %by, "Claude token added");
    Ok(())
}

/// Stops relaying under a Claude token: one added from the page is forgotten; the file's is
/// revoked until the file has another token under the name.
pub async fn revoke_claude(hub: &Hub, name: &str, by: &str) -> Result<(), Status> {
    let Some(token) = hub.claude_tokens.get(name) else {
        return Err(Status::not_found(format!("no Claude token named {name}")));
    };
    let added = sqlx::query("SELECT 1 FROM claude_secrets WHERE name = ?1 AND bootstrap = 0 AND revoked_ms IS NULL")
        .bind(name)
        .fetch_optional(&hub.db.pool)
        .await
        .map_err(internal)?
        .is_some();
    let now = now_ms();
    if added {
        sqlx::query(
            "UPDATE claude_secrets SET revoked_ms = ?2, revoked_by = ?3, nonce = x'', sealed = x'' WHERE name = ?1",
        )
        .bind(name)
        .bind(now)
        .bind(by)
        .execute(&hub.db.pool)
        .await
        .map_err(internal)?;
    } else {
        sqlx::query(
            "INSERT INTO claude_secrets (name, person, bootstrap, fingerprint, nonce, sealed, created_ms, created_by, revoked_ms, revoked_by)
             VALUES (?1, ?2, 1, ?3, x'', x'', ?4, 'the token file', ?4, ?5)
             ON CONFLICT (name) DO UPDATE SET bootstrap = 1, fingerprint = excluded.fingerprint, nonce = x'', sealed = x'',
               revoked_ms = excluded.revoked_ms, revoked_by = excluded.revoked_by",
        )
        .bind(name)
        .bind(OWNER)
        .bind(fingerprint(&token))
        .bind(now)
        .bind(by)
        .execute(&hub.db.pool)
        .await
        .map_err(internal)?;
    }
    hub.claude_tokens.remove(name);
    tracing::info!(%name, %by, "Claude token revoked");
    Ok(())
}

/// What the admin page lists: people, client and node tokens (never their values), and the
/// Claude tokens by name. Revoked ones are listed too, marked.
pub async fn list(hub: &Hub) -> Result<Value, Status> {
    let db = &hub.db.pool;
    let mut people = vec![
        json!({"name": OWNER, "role": "admin", "owner": true, "created_ms": 0, "created_by": "", "offboarded_ms": null}),
    ];
    for r in
        sqlx::query("SELECT name, role, created_ms, created_by, offboarded_ms, offboarded_by FROM people ORDER BY name")
            .fetch_all(db)
            .await
            .map_err(internal)?
    {
        people.push(json!({
            "name": r.get::<String, _>("name"), "role": r.get::<String, _>("role"), "owner": false,
            "created_ms": r.get::<i64, _>("created_ms"), "created_by": r.get::<String, _>("created_by"),
            "offboarded_ms": r.get::<Option<i64>, _>("offboarded_ms"), "offboarded_by": r.get::<Option<String>, _>("offboarded_by"),
        }));
    }
    let tokens: Vec<Value> = sqlx::query(
        "SELECT id, kind, name, person, app, device, bootstrap, created_ms, created_by, revoked_ms, revoked_by FROM tokens
         ORDER BY kind, name, created_ms",
    )
    .fetch_all(db)
    .await
    .map_err(internal)?
    .into_iter()
    .map(|r| {
        json!({
            "id": r.get::<String, _>("id"), "kind": r.get::<String, _>("kind"), "name": r.get::<String, _>("name"),
            "person": r.get::<String, _>("person"), "app": r.get::<String, _>("app"),
            "device": r.get::<String, _>("device"), "bootstrap": r.get::<i64, _>("bootstrap") == 1,
            "created_ms": r.get::<i64, _>("created_ms"), "created_by": r.get::<String, _>("created_by"),
            "revoked_ms": r.get::<Option<i64>, _>("revoked_ms"), "revoked_by": r.get::<Option<String>, _>("revoked_by"),
        })
    })
    .collect();
    let rows = sqlx::query(
        "SELECT name, person, bootstrap, created_ms, created_by, revoked_ms, revoked_by FROM claude_secrets",
    )
    .fetch_all(db)
    .await
    .map_err(internal)?;
    let mut claude = Vec::new();
    let live = hub.claude_tokens.names();
    for name in &live {
        let row = rows.iter().find(|r| r.get::<String, _>("name") == *name && r.get::<i64, _>("bootstrap") == 0);
        claude.push(json!({
            "name": name,
            "person": row.map(|r| r.get::<String, _>("person")).unwrap_or_else(|| OWNER.to_string()),
            "bootstrap": row.is_none(),
            "created_ms": row.map(|r| r.get::<i64, _>("created_ms")),
            "created_by": row.map(|r| r.get::<String, _>("created_by")),
            "revoked_ms": null, "revoked_by": null,
        }));
    }
    for r in rows.iter().filter(|r| r.get::<Option<i64>, _>("revoked_ms").is_some()) {
        let name: String = r.get("name");
        if live.contains(&name) {
            continue;
        }
        claude.push(json!({
            "name": name, "person": r.get::<String, _>("person"), "bootstrap": r.get::<i64, _>("bootstrap") == 1,
            "created_ms": r.get::<i64, _>("created_ms"), "created_by": r.get::<String, _>("created_by"),
            "revoked_ms": r.get::<Option<i64>, _>("revoked_ms"), "revoked_by": r.get::<Option<String>, _>("revoked_by"),
        }));
    }
    Ok(json!({"people": people, "tokens": tokens, "claude": claude, "secrets_key": hub.secrets_key.is_some()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minted_token_names_its_kind_and_carries_256_bits() {
        let t = mint(Kind::Client);
        assert!(t.starts_with("sc_"));
        assert_eq!(URL_SAFE_NO_PAD.decode(&t[3..]).unwrap().len(), 32);
        assert!(mint(Kind::Node).starts_with("sn_"));
        assert_ne!(mint(Kind::Node), mint(Kind::Node));
    }

    #[test]
    fn a_sealed_token_opens_only_under_its_key_and_its_name() {
        let key = SecretsKey::parse(&"ab".repeat(32)).unwrap();
        let (nonce, sealed) = key.seal("work", "sk-ant-oat01-secret");
        assert!(!sealed.windows(6).any(|w| w == b"secret"));
        assert_eq!(key.open("work", &nonce, &sealed).unwrap(), "sk-ant-oat01-secret");
        assert!(key.open("personal", &nonce, &sealed).is_err());
        let other = SecretsKey::parse(&STANDARD.encode([7u8; 32])).unwrap();
        assert!(other.open("work", &nonce, &sealed).is_err());
        // Two seals of one token differ: a fresh nonce each.
        assert_ne!(key.seal("work", "t").1, key.seal("work", "t").1);
        assert!(SecretsKey::parse("abcd").is_err());
    }
}
