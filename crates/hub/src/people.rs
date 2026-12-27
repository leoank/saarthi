//! People and secrets (ADR-0082, phase PHS-20261126-f3e51h item 20): onboarding and
//! offboarding people, client and node tokens added, revoked and rotated from the admin
//! page and kept as hashes, and accounts added there kept sealed under the key in
//! `--secrets-key-file`. The token files bootstrap the hub: their lines are listed, and a
//! revocation of one holds while the line stays.

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::Serialize;
use sqlx::Row;
use tonic::Status;

use crate::db::Db;
use crate::live::News;
use crate::node_service::{Hub, now_ms};
use crate::tokens::{Holder, Tokens, hash};

pub const ROLES: [&str; 3] = ["admin", "member", "monitor"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Client,
    Node,
    /// A program held to a grant, whose name here is its id ([`crate::apps`]).
    App,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "client" => Some(Self::Client),
            "node" => Some(Self::Node),
            "app" => Some(Self::App),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Node => "node",
            Self::App => "app",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Client => "sc_",
            Self::Node => "sn_",
            Self::App => "sa_",
        }
    }
}

/// A new token: 32 random bytes, base64url, after a prefix naming its kind.
pub fn mint(kind: Kind) -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the system's random source");
    format!("{}{}", kind.prefix(), URL_SAFE_NO_PAD.encode(bytes))
}

/// The key accounts added from the admin page are sealed under: 32 bytes, written in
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

/// How long an enrolment link stays good.
pub const ENROL_MS: i64 = 24 * 3600 * 1000;

/// A random secret, base64url, with a prefix naming its kind.
pub(crate) fn secret(prefix: &str) -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the OS's random source");
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes))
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
        "SELECT t.id, t.name, t.person, t.app, t.hash, coalesce(i.machine, 0) AS machine, coalesce(i.waits, 0) AS waits
         FROM tokens t LEFT JOIN invited i ON i.token = t.id WHERE t.kind = ?1 AND t.bootstrap = 0 AND t.revoked_ms IS NULL",
    )
    .bind(kind.as_str())
    .fetch_all(&db.pool)
    .await?;
    for r in added {
        tokens.insert(
            r.get("hash"),
            Holder {
                id: r.get("id"),
                name: r.get("name"),
                person: r.get("person"),
                app: r.get("app"),
                machine: r.get("machine"),
                waits: r.get("waits"),
            },
        );
    }
    let was: Vec<(String, String, String)> =
        sqlx::query_as("SELECT name, person, hash FROM tokens WHERE kind = ?1 AND revoked_ms IS NOT NULL ORDER BY created_ms DESC, rowid DESC")
            .bind(kind.as_str())
            .fetch_all(&db.pool)
            .await?;
    let mut holders = tokens.holders();
    // What waits comes first, so that a name stands for what it waits to take the place of.
    holders.sort_by_key(|(_, h)| !h.waits);
    for (_, holder) in &holders {
        stands_for(authz, kind, holder)?;
    }
    for (name, person, hash) in was {
        authz.once_held(kind.as_str(), &name, &person);
        tokens.was(hash, person);
    }
    Ok(())
}

/// Tells the policies whose this is by its name, and what.
pub(crate) fn stands_for(authz: &crate::authz::Authz, kind: Kind, h: &Holder) -> Result<()> {
    match kind {
        Kind::Client => authz.set_client(&h.name, &h.person, h.machine),
        Kind::Node => {
            authz.own_node(&h.name, &h.person);
            Ok(())
        }
        // With its grant, by [`crate::apps::tell`].
        Kind::App => Ok(()),
    }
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

pub(crate) fn conflict(m: impl Into<String>) -> Status {
    Status::already_exists(m.into())
}

pub(crate) fn internal(e: impl std::fmt::Display) -> Status {
    tracing::warn!(error = %e, "people and secrets");
    Status::internal("the hub could not change its record")
}

/// A person the hub knows and who still holds anything: the owner, or one onboarded and not
/// offboarded.
pub(crate) async fn active_person(hub: &Hub, name: &str) -> Result<bool, Status> {
    if name == hub.authz.owner() {
        return Ok(true);
    }
    let row = sqlx::query("SELECT 1 FROM people WHERE name = ?1 AND offboarded_ms IS NULL")
        .bind(name)
        .fetch_optional(&hub.db.pool)
        .await
        .map_err(internal)?;
    Ok(row.is_some())
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Onboards a person in a role; one offboarded comes back.
pub async fn onboard(hub: &Hub, name: &str, role: &str, by: &str) -> Result<(), Status> {
    if !valid_name(name) {
        return Err(Status::invalid_argument("a name is letters, digits, - and _ only"));
    }
    if !ROLES.contains(&role) {
        return Err(Status::invalid_argument("the role is admin, member or monitor"));
    }
    let _changing = hub.changing.lock().await;
    if active_person(hub, name).await? {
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

/// Ends on the record what ran on machines that the hub hears no more of, as their credentials are over: there it may run on.
async fn hear_no_more(hub: &Hub, machines: &[String]) -> Result<(), Status> {
    let gone = async {
        let over = |n: &crate::db::NodeRow| {
            hub.has_no_way_in(&n.name) && (machines.contains(&n.name) || crate::apps::of_node(&n.name).is_some())
        };
        for node in hub.db.nodes().await?.into_iter().filter(over).map(|n| n.id) {
            let live = crate::db::Filter { node: node.clone(), ended: Some(false), ..Default::default() };
            for mut session in hub.db.sessions(&live).await? {
                session.ended_ms = Some(now_ms());
                hub.db.store_session(&node, &session).await?;
                for s in hub.db.end_turns(&node, &session.id, now_ms()).await? {
                    crate::node_service::tell(hub, s).await?;
                }
                crate::node_service::publish_session(hub, &node, &session.id).await?;
            }
            // One that was away already has no link that ends.
            hub.show_node(&node).await?;
        }
        anyhow::Ok(())
    };
    gone.await.map_err(internal)
}

/// Offboards a person: every token they hold revoked (their open streams closed), their
/// Claude accounts no longer relayed, their passkeys, sign-ins and unused links gone. Their
/// sessions stay in history under them. The owner cannot be offboarded.
pub async fn offboard(hub: &Hub, name: &str, by: &str) -> Result<(), Status> {
    if name == hub.authz.owner() {
        return Err(Status::failed_precondition("the owner cannot be offboarded"));
    }
    let _changing = hub.changing.lock().await;
    if !active_person(hub, name).await? {
        return Err(Status::not_found(format!("no person {name}")));
    }
    let now = now_ms();
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM tokens WHERE person = ?1 AND revoked_ms IS NULL")
        .bind(name)
        .fetch_all(&hub.db.pool)
        .await
        .map_err(internal)?;
    let machines: Vec<String> =
        hub.node_tokens.holders().into_iter().map(|(_, h)| h).filter(|h| h.person == name).map(|h| h.name).collect();
    let accounts: Vec<String> =
        sqlx::query_scalar("SELECT name FROM accounts WHERE person = ?1 AND revoked_ms IS NULL")
            .bind(name)
            .fetch_all(&hub.db.pool)
            .await
            .map_err(internal)?;
    let mut had = Vec::new();
    for a in &accounts {
        let with = sqlx::query_scalar::<_, String>("SELECT person FROM shares WHERE account = ?1").bind(a);
        had.push((a, with.fetch_all(&hub.db.pool).await.map_err(internal)?));
    }
    let holders = |kind| tokens_of(hub, kind).holders().into_iter().map(|(_, h)| h).filter(|h| h.person == name);
    let hears: Vec<String> =
        [Kind::Client, Kind::App].into_iter().flat_map(|k| holders(k).map(move |h| heard_as(k, &h.name))).collect();
    let mut tx = hub.db.pool.begin().await.map_err(internal)?;
    for q in [
        "UPDATE tokens SET revoked_ms = ?2, revoked_by = ?3 WHERE person = ?1 AND revoked_ms IS NULL",
        "UPDATE accounts SET revoked_ms = ?2, revoked_by = ?3, nonce = NULL, sealed = NULL WHERE person = ?1 AND revoked_ms IS NULL",
        "UPDATE people SET offboarded_ms = ?2, offboarded_by = ?3 WHERE name = ?1",
    ] {
        sqlx::query(q).bind(name).bind(now).bind(by).execute(&mut *tx).await.map_err(internal)?;
    }
    for q in [
        "DELETE FROM shares WHERE person = ?1 OR account IN (SELECT name FROM accounts WHERE person = ?1)",
        // Their rules go, and what those gave stays on the record.
        "UPDATE label_sources SET kind = 'person', by = '', person = '' WHERE kind = 'rule' AND person = ?1",
        "DELETE FROM rules WHERE person = ?1",
        "DELETE FROM passkeys WHERE person = ?1",
        "DELETE FROM admin_sessions WHERE person = ?1",
        "DELETE FROM enrolments WHERE person = ?1 OR used_ms IS NULL AND created_by IN (
           SELECT 'Saarthi::Person::\"' || ?1 || '\"' UNION
           SELECT 'Saarthi::Client::\"' || name || '\"' FROM tokens WHERE kind = 'client' AND person = ?1)",
        "UPDATE invites SET withdrawn_ms = unixepoch() * 1000
         WHERE used_ms IS NULL AND withdrawn_ms IS NULL AND (person = ?1 OR created_by = 'Saarthi::Person::\"' || ?1 || '\"'
           OR by_token IN (SELECT id FROM tokens WHERE person = ?1))",
    ] {
        sqlx::query(q).bind(name).execute(&mut *tx).await.map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    for id in &ids {
        hub.client_tokens.remove(id);
        hub.node_tokens.remove(id);
        hub.app_tokens.remove(id);
        hub.activity.revoke(id);
    }
    hub.db.forget_endpoints(|client| hears.iter().any(|h| h == client)).await.map_err(internal)?;
    for a in &accounts {
        hub.accounts.remove(a);
    }
    hub.authz.retire_person(name).map_err(internal)?;
    crate::apps::tell(&hub.db, &hub.authz, "").await.map_err(internal)?;
    crate::accounts::tell(&hub.db, &hub.authz, "").await.map_err(internal)?;
    // What acts for them holds no credential of theirs: a session calls by its machine's.
    hub.live.tell(News::Rights);
    hear_no_more(hub, &machines).await?;
    for (account, people) in had {
        crate::accounts::say_shared_no_more(hub, account, &people).await;
    }
    tracing::info!(person = %name, %by, tokens = ids.len(), accounts = accounts.len(), "person offboarded");
    Ok(())
}

/// As a credential's pushes are filed, by the name of who calls with it; a machine has none.
pub(crate) fn heard_as(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Client => name.into(),
        Kind::App => format!("app:{name}"),
        Kind::Node => format!("node:{name}"),
    }
}

pub(crate) fn tokens_of(hub: &Hub, kind: Kind) -> &Tokens {
    match kind {
        Kind::Client => &hub.client_tokens,
        Kind::Node => &hub.node_tokens,
        Kind::App => &hub.app_tokens,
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
    if kind == Kind::App {
        return Err(Status::invalid_argument("an app is invited, with its grant"));
    }
    check_device(kind, device)?;
    let _changing = hub.changing.lock().await;
    if !active_person(hub, person).await? {
        return Err(Status::not_found(format!("no person {person}")));
    }
    let tokens = tokens_of(hub, kind);
    if tokens.names().iter().any(|n| n == name) {
        return Err(conflict(format!("a {} named {name} has a token: rotate or revoke it", kind.as_str())));
    }
    not_anothers(hub, kind, name, person).await?;
    if !app.is_empty() && !hub.client_tokens.names().iter().any(|n| n == app) {
        return Err(Status::not_found(format!("no client {app} for the node to be in")));
    }
    issue(hub, kind, name, person, app, device, by, None).await
}

/// Refuses a name that somebody else held before: what a client launched is its person's by its name, and a machine keeps by
/// its name all that it has on the record.
pub(crate) async fn not_anothers(hub: &Hub, kind: Kind, name: &str, person: &str) -> Result<(), Status> {
    let last: Option<String> = sqlx::query_scalar(
        "SELECT person FROM tokens WHERE kind = ?1 AND name = ?2 ORDER BY created_ms DESC, rowid DESC LIMIT 1",
    )
    .bind(kind.as_str())
    .bind(name)
    .fetch_optional(&hub.db.pool)
    .await
    .map_err(internal)?;
    // Of a line that is gone from a token file, which was the owner's, only what it did says that it was there.
    let was = match (last, kind) {
        (Some(person), _) => Some(person),
        (None, Kind::Client) => {
            sqlx::query_scalar("SELECT ?2 FROM sessions WHERE launched_by = 'client:' || ?1 LIMIT 1")
                .bind(name)
                .bind(hub.authz.owner())
                .fetch_optional(&hub.db.pool)
                .await
                .map_err(internal)?
        }
        // Its id is no other's.
        (None, Kind::App) => None,
        (None, Kind::Node) => sqlx::query_scalar("SELECT ?2 FROM nodes WHERE name = ?1")
            .bind(name)
            .bind(hub.authz.owner())
            .fetch_optional(&hub.db.pool)
            .await
            .map_err(internal)?,
    };
    match was {
        Some(was) if was != person => {
            Err(conflict(format!("{name} was another's, and what it did stays theirs: pick another name")))
        }
        _ => Ok(()),
    }
}

/// What a client may be said to be; the empty one is not said.
pub(crate) fn check_device(kind: Kind, device: &str) -> Result<(), Status> {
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

#[allow(clippy::too_many_arguments)]
async fn issue(
    hub: &Hub,
    kind: Kind,
    name: &str,
    person: &str,
    app: &str,
    device: &str,
    by: &str,
    instead_of: Option<&str>,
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
    // What a machine's is stays one.
    let machine = match instead_of {
        Some(old) => sqlx::query_scalar(
            "INSERT INTO invited (token, invite, machine, waits)
             SELECT ?1, invite, machine, 0 FROM invited WHERE token = ?2 RETURNING machine",
        )
        .bind(&id)
        .bind(old)
        .fetch_optional(&hub.db.pool)
        .await
        .map_err(internal)?
        .unwrap_or(false),
        None => false,
    };
    let holder =
        Holder { id: id.clone(), name: name.into(), person: person.into(), app: app.into(), machine, waits: false };
    stands_for(&hub.authz, kind, &holder).map_err(internal)?;
    tokens_of(hub, kind).insert(h, holder);
    if kind == Kind::App {
        crate::apps::tell(&hub.db, &hub.authz, name).await.map_err(internal)?;
    }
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

/// By whom something was done, `Saarthi::Client::"phone"`, as `who` is told: of another person's client that it was theirs,
/// as what they call their devices is no business of others.
pub(crate) fn as_told(hub: &Hub, who: &crate::who::Who, by: String) -> String {
    let client = by.strip_prefix("Saarthi::Client::\"").and_then(|c| c.strip_suffix('"'));
    let Some(person) = client.map(|c| hub.client_tokens.person_of(c).unwrap_or_else(|| hub.authz.owner().into()))
    else {
        return by;
    };
    let all = hub.authz.allows(who, "ManageTokens", crate::authz::Res::Hub, serde_json::json!({}));
    if all || person == who.person() { by } else { crate::authz::uid("Person", &person).to_string() }
}

/// Revokes a token: its next call fails, what it has open (a watch, a node's link) closes now, and its invites that
/// nobody took are over. A token-file line's revocation holds while the line stays. With `invited` all that it invited
/// goes too, and what that did; otherwise it is said what is left of that, by the ids.
pub async fn revoke_token(hub: &Hub, id: &str, invited: bool, by: &str) -> Result<Vec<String>, Status> {
    let _changing = hub.changing.lock().await;
    let mut came = crate::invites::came_of(&hub.db, id).await?;
    let machines: Vec<String> = hub.node_tokens.holders().into_iter().map(|(_, h)| h.name).collect();
    revoke(hub, id, by).await?;
    if invited {
        for id in came.drain(..) {
            revoke(hub, &id, by).await?;
        }
    }
    hear_no_more(hub, &machines).await?;
    Ok(came)
}

pub(crate) async fn revoke(hub: &Hub, id: &str, by: &str) -> Result<(), Status> {
    let (kind, name, ..) = live_token(&hub.db, id).await?;
    let mut tx = hub.db.pool.begin().await.map_err(internal)?;
    let now = now_ms();
    sqlx::query("UPDATE tokens SET revoked_ms = ?2, revoked_by = ?3 WHERE id = ?1")
        .bind(id)
        .bind(now)
        .bind(by)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query(
        "UPDATE invites SET withdrawn_ms = ?2 WHERE by_token = ?1 AND used_ms IS NULL AND withdrawn_ms IS NULL",
    )
    .bind(id)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    if kind == Kind::Client {
        sqlx::query("DELETE FROM enrolments WHERE created_by = ?1 AND used_ms IS NULL")
            .bind(crate::who::Who::client(&name, "").recorded())
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    tokens_of(hub, kind).remove(id);
    hub.activity.revoke(id);
    // Rotated, it is told where to anew, by whoever has the new one.
    let its = heard_as(kind, &name);
    hub.db.forget_endpoints(|client| client == its).await.map_err(internal)?;
    if kind == Kind::App {
        crate::apps::tell(&hub.db, &hub.authz, &name).await.map_err(internal)?;
        hub.live.tell(News::Rights);
    }
    tracing::info!(kind = kind.as_str(), %name, %by, "token revoked");
    Ok(())
}

/// A new token for the same name and person in place of this one, which is revoked.
pub async fn rotate_token(hub: &Hub, id: &str, by: &str) -> Result<(String, String), Status> {
    let _changing = hub.changing.lock().await;
    let (kind, name, person, app) = live_token(&hub.db, id).await?;
    let device: String = sqlx::query_scalar("SELECT device FROM tokens WHERE id = ?1")
        .bind(id)
        .fetch_one(&hub.db.pool)
        .await
        .map_err(internal)?;
    revoke(hub, id, by).await?;
    issue(hub, kind, &name, &person, &app, &device, by, Some(id)).await
}

/// A person, as an admin sees them.
#[derive(Serialize)]
pub struct Person {
    pub name: String,
    pub role: String,
    pub owner: bool,
    pub created_ms: i64,
    pub created_by: String,
    pub offboarded_ms: Option<i64>,
    pub offboarded_by: Option<String>,
    pub passkeys: u32,
    /// Registering a passkey signs in too.
    pub last_signin_ms: i64,
}

/// The owner, then everyone who was ever onboarded.
pub async fn people(hub: &Hub) -> Result<Vec<Person>, Status> {
    let rows = sqlx::query(
        "SELECT p.*, (SELECT COUNT(*) FROM passkeys WHERE person = p.name) AS passkeys,
           (SELECT MAX(MAX(created_ms, COALESCE(last_used_ms, 0))) FROM passkeys WHERE person = p.name) AS signed_in
         FROM (SELECT ?1 AS name, 'admin' AS role, 1 AS owner, 0 AS created_ms, '' AS created_by,
                 NULL AS offboarded_ms, NULL AS offboarded_by
               UNION ALL SELECT name, role, 0, created_ms, created_by, offboarded_ms, offboarded_by FROM people) p
         ORDER BY owner DESC, name",
    )
    .bind(hub.authz.owner())
    .fetch_all(&hub.db.pool)
    .await
    .map_err(internal)?;
    let person = |r: sqlx::sqlite::SqliteRow| Person {
        name: r.get("name"),
        role: r.get("role"),
        owner: r.get("owner"),
        created_ms: r.get("created_ms"),
        created_by: r.get("created_by"),
        offboarded_ms: r.get("offboarded_ms"),
        offboarded_by: r.get("offboarded_by"),
        passkeys: r.get("passkeys"),
        last_signin_ms: r.get::<Option<i64>, _>("signed_in").unwrap_or(0),
    };
    Ok(rows.into_iter().map(person).collect())
}

/// A client's or a node's token, but for its value.
#[derive(Serialize, sqlx::FromRow)]
pub struct Credential {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub person: String,
    pub app: String,
    pub device: String,
    /// Of the hub's token files.
    pub bootstrap: bool,
    pub created_ms: i64,
    pub created_by: String,
    pub revoked_ms: Option<i64>,
    pub revoked_by: Option<String>,
    /// The invite that made it, if one did; and whether that was a machine's, and it waits for its first use.
    pub invite: String,
    pub machine: bool,
    pub waits: bool,
}

/// Every token there is or was.
pub async fn credentials(hub: &Hub) -> Result<Vec<Credential>, Status> {
    sqlx::query_as(
        "SELECT t.*, coalesce(i.invite, '') AS invite, coalesce(i.machine, 0) AS machine, coalesce(i.waits, 0) AS waits
         FROM tokens t LEFT JOIN invited i ON i.token = t.id ORDER BY kind, name, created_ms",
    )
    .fetch_all(&hub.db.pool)
    .await
    .map_err(internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_endpoint_ends_with_the_credential_that_it_was_told_by() {
        let dir = tempfile::tempdir().unwrap();
        let build = async |clients: &str| {
            let cfg = crate::config::Config::new(
                dir.path().join("hub.db"),
                Tokens::parse("").unwrap(),
                Tokens::parse(clients).unwrap(),
            );
            Hub::build(cfg).await.unwrap()
        };
        let hears = async |hub: &Hub| {
            let all = hub.db.push_endpoints_by_client().await.unwrap();
            all.into_iter().map(|(_, client)| client).collect::<Vec<_>>()
        };
        let hub = build("phone t-phone\nlost t-lost\nold t-old\n").await;
        for client in ["phone", "lost", "old"] {
            hub.db.add_push_endpoint(client, &format!("http://up/{client}"), 1).await.unwrap();
        }
        let id = hub.client_tokens.holders().into_iter().find(|(_, h)| h.name == "lost").unwrap().1.id;
        rotate_token(&hub, &id, "x").await.unwrap();
        assert_eq!(hears(&hub).await, ["phone", "old"], "whoever had it before is not who has the new one");
        // Its line is gone from the file, or it was revoked by a hub that did not forget.
        assert_eq!(hears(&build("phone t-phone\nlost t-lost\n").await).await, ["phone"]);
    }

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
