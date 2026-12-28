//! Invites of devices, machines and apps (ADR-0109). One is a link with a code that is good once and for a short time. Whoever
//! joins makes their own secrets and gives the hub the hashes, so that no secret is ever here, nor on the way. A lost
//! answer costs nothing: the same hashes with the same code are answered as before for as long as the invite is good.
//!
//! What a stranger may learn of a code is whether it is good and nothing more: one that never was, one that was used, one
//! that is over and one that was withdrawn are answered in the same words and no sooner than each other.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use saarthi_proto::control::v2::{
    Grant, Invited, InvitedResponse, RedeemRequest, RedeemResponse, invited, invited_response,
};
use serde_json::json;
use sqlx::Row;
use tokio::sync::Semaphore;
use tokio::time::Instant;
use tonic::Status;

use crate::authz::Res;
use crate::node_service::{Hub, now_ms};
use crate::people::{self, Kind, active_person, conflict, internal, not_anothers, valid_name};
use crate::tokens::{Holder, hash};
use crate::who::Who;

/// What each code begins with, so that one is known from a token.
pub(crate) const CODE: &str = "si_";

/// How long one is good unless it is asked for longer, and the longest.
pub const SOON_MS: i64 = 10 * 60 * 1000;
pub const MOST_MS: i64 = 24 * 60 * 60 * 1000;

/// Before this nobody is told that a code is not good, so that how long the hub looked says nothing.
const NO_SOONER: Duration = Duration::from_millis(300);
/// How many codes that are not good an address may try in a minute. A code has 128 random bits: this is for the hub's
/// peace, not for theirs.
const TRIES: u32 = 10;
/// How many calls that nobody is known by are looked at at once.
const AT_ONCE: usize = 16;

/// What this hub's invites say, and who tries codes.
pub struct Invites {
    /// How the hub is called to whoever joins.
    pub name: String,
    /// Where nodes and clients reach it, unless whoever invites says it.
    pub address: Option<String>,
    /// The tailnet's key that an invite may carry when that is asked for. It outlives the invite.
    pub authkey: Option<PathBuf>,
    tries: Mutex<HashMap<String, (Instant, u32)>>,
    at_once: Semaphore,
}

impl Invites {
    pub fn new(name: String, address: Option<String>, authkey: Option<PathBuf>) -> Self {
        Self { name, address, authkey, tries: Default::default(), at_once: Semaphore::new(AT_ONCE) }
    }

    /// Whether another code may be tried from there, whatever became of the earlier.
    fn may_try(&self, from: &str) -> Result<(), Status> {
        let mut tries = self.tries.lock().expect("not poisoned");
        tries.retain(|_, (since, _)| since.elapsed() < Duration::from_secs(60));
        match tries.get(from) {
            Some((_, n)) if *n >= TRIES => {
                Err(Status::resource_exhausted("too many codes that are not good came from here: wait a minute"))
            }
            _ => Ok(()),
        }
    }

    fn missed(&self, from: &str) {
        let mut tries = self.tries.lock().expect("not poisoned");
        tries.entry(from.into()).or_insert((Instant::now(), 0)).1 += 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum For {
    /// A phone, a laptop or a program.
    Client,
    /// A node, and its person's client there.
    Machine,
    /// A program that is held to a grant.
    App,
}

impl For {
    fn as_str(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Machine => "machine",
            Self::App => "app",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "machine" => Self::Machine,
            "app" => Self::App,
            _ => Self::Client,
        }
    }

    /// The credentials that it makes.
    fn kinds(self) -> &'static [Kind] {
        match self {
            Self::Client => &[Kind::Client],
            Self::Machine => &[Kind::Client, Kind::Node],
            Self::App => &[Kind::App],
        }
    }
}

/// An invite as it is asked for.
pub struct Wanted {
    pub kind: For,
    pub person: String,
    /// Empty for whoever joins to say, which only a client's may be.
    pub name: String,
    pub device: String,
    pub replace: bool,
    /// 0 for the usual time.
    pub for_ms: i64,
    pub tailnet: bool,
    /// Empty for where the hub itself says it is.
    pub address: String,
    /// An app's.
    pub grant: Grant,
}

pub struct Made {
    pub id: String,
    /// With its code, which is nowhere else.
    pub link: String,
    pub expires_ms: i64,
}

impl std::fmt::Debug for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the invite {}", self.id)
    }
}

/// Why a code is not taken.
enum No {
    /// In no more words than these.
    NotGood,
    Said(Status),
}

impl From<Status> for No {
    fn from(s: Status) -> Self {
        Self::Said(s)
    }
}

fn not_good() -> Status {
    Status::not_found("this invite was used, or is over: ask for another")
}

fn wrong(e: sqlx::Error) -> No {
    No::Said(internal(e))
}

/// A value in a link's query.
fn enc(value: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    value.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The SHA-256 of a secret that whoever joins made, in lower hex as the hub keeps it.
fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Hub {
    /// Makes an invite. It takes who may manage the clients of the person that it is for: themselves, or an admin.
    pub(crate) async fn make_invite(&self, who: &Who, mut w: Wanted) -> Result<Made, Status> {
        // Nobody named is whoever asks; at the hub's own machine the owner.
        if w.person.is_empty() {
            w.person = if *who == Who::Socket { self.authz.owner() } else { who.person() }.into();
        }
        if *who != Who::Socket {
            self.authz.check(who, "ManageClients", Res::Person(&w.person), json!({}))?;
        }
        if !w.name.is_empty() && !valid_name(&w.name) {
            return Err(Status::invalid_argument("a name is letters, digits, - and _ only"));
        }
        if w.kind != For::Client && w.name.is_empty() {
            return Err(Status::invalid_argument(format!("name the {}", w.kind.as_str())));
        }
        if w.replace && w.kind != For::Machine {
            return Err(Status::invalid_argument("only a machine takes the place of another"));
        }
        people::check_device(Kind::Client, &w.device)?;
        if !(0..=MOST_MS).contains(&w.for_ms) {
            return Err(Status::invalid_argument("an invite is good for a day at most"));
        }
        let address = Some(w.address).filter(|a| !a.is_empty()).or_else(|| self.invites.address.clone());
        let address = address.ok_or_else(|| {
            Status::failed_precondition("say where this hub is reached: start it with --address, or name it here")
        })?;
        if !reqwest::Url::parse(&address).is_ok_and(|u| ["http", "https"].contains(&u.scheme()) && u.has_host()) {
            return Err(Status::invalid_argument("the hub's address is as http://saarthi-hub:7700"));
        }
        let key = match (&self.invites.authkey, w.tailnet) {
            (_, false) => None,
            // It opens the network for longer than the invite and for more than one device: no member's to give away.
            (_, true) if *who != Who::Socket && !self.authz.allows(who, "ManageTokens", Res::Hub, json!({})) => {
                return Err(Status::permission_denied("the tailnet's key goes into an invite by an admin alone"));
            }
            (None, true) => {
                return Err(Status::failed_precondition(
                    "this hub has no key of its tailnet to hand out: start it with --invite-authkey-file",
                ));
            }
            (Some(file), true) => Some(tokio::fs::read_to_string(file).await.map_err(|e| {
                tracing::error!(file = %file.display(), error = %e, "the tailnet's key for invites cannot be read");
                Status::failed_precondition("the hub cannot read the tailnet's key that it is to hand out")
            })?),
        };
        let _changing = self.changing.lock().await;
        if !active_person(self, &w.person).await? {
            return Err(Status::not_found(format!("no person {}", w.person)));
        }
        if !w.name.is_empty() {
            self.name_is_free(w.kind, &w.name, &w.person, w.replace).await?;
        }
        let may = match w.kind {
            For::App => Some(json!(self.granted(&w.person, &w.grant).await?).to_string()),
            _ => None,
        };
        let mut code = [0u8; 16];
        getrandom::fill(&mut code).expect("the system's random source");
        let code = format!("{CODE}{}", URL_SAFE_NO_PAD.encode(code));
        let (id, now) = (format!("i_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]), now_ms());
        let expires_ms = now + if w.for_ms == 0 { SOON_MS } else { w.for_ms };
        let mut tx = self.db.pool.begin().await.map_err(internal)?;
        sqlx::query(
            "INSERT INTO invites (id, hash, kind, person, name, device, replaces, created_by, by_token, created_ms, expires_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )
        .bind(&id)
        .bind(hash(&code))
        .bind(w.kind.as_str())
        .bind(&w.person)
        .bind(&w.name)
        .bind(&w.device)
        .bind(w.replace)
        .bind(who.recorded())
        .bind(who.token())
        .bind(now)
        .bind(expires_ms)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        if let Some(may) = may {
            let sql = "INSERT INTO app_invites (invite, may) VALUES (?1, ?2)";
            sqlx::query(sql).bind(&id).bind(may).execute(&mut *tx).await.map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        tracing::info!(invite = %id, kind = w.kind.as_str(), person = %w.person, name = %w.name, by = %who.recorded(), "invited");
        let mut link = format!("saarthi://join?v=2&hub={}&kind={}&code={code}", enc(&address), w.kind.as_str());
        if let Some(key) = key {
            link += &format!("&tailnet_key={}", enc(key.trim()));
        }
        Ok(Made { id, link, expires_ms })
    }

    /// Whether what `kind` makes can be called so: nobody has the name now, unless it is this person's machine whose
    /// place is taken, and it was nobody else's before.
    async fn name_is_free(&self, kind: For, name: &str, person: &str, replace: bool) -> Result<(), Status> {
        if kind == For::App {
            // Its id is told from any other's. Two of the same name are for its owner alone to mix up, and nobody else
            // hears that there is one.
            let own = |h: &Holder| h.person == person && crate::apps::name_in(&h.name) == name;
            return match self.app_tokens.holders().iter().any(|(_, h)| own(h)) {
                true => Err(conflict(format!("there is an app called {name} already"))),
                false => Ok(()),
            };
        }
        for kind in kind.kinds() {
            let holders = people::tokens_of(self, *kind).holders();
            let held = holders.iter().find(|(_, h)| h.name == name);
            if held.is_some_and(|(_, h)| !replace || h.person != person) {
                return Err(conflict(format!("there is a {} called {name} already", kind.as_str())));
            }
            not_anothers(self, *kind, name, person).await?;
        }
        Ok(())
    }

    /// What a code invites to, without spending it. `from` is where whoever asks is.
    pub(crate) async fn look_at_invite(&self, code: &str, from: &str) -> Result<InvitedResponse, Status> {
        self.with_a_code(from, async {
            let i = self.good(code, None).await?;
            Ok(InvitedResponse {
                kind: match For::parse(i.get("kind")) {
                    For::Client => invited_response::Kind::Client.into(),
                    For::Machine => invited_response::Kind::Machine.into(),
                    For::App => invited_response::Kind::App.into(),
                },
                person: i.get("person"),
                name: i.get("name"),
                hub: self.invites.name.clone(),
                expires_ms: i.get("expires_ms"),
                replaces: i.get("replaces"),
            })
        })
        .await
    }

    /// Takes an invite: from now on the hub knows the secrets whose hashes these are.
    pub(crate) async fn redeem(&self, r: RedeemRequest, from: &str) -> Result<RedeemResponse, Status> {
        self.with_a_code(from, async {
            let _changing = self.changing.lock().await;
            self.redeemed(&r, from).await
        })
        .await
    }

    /// Does what takes a code, for somebody of whom nothing else is known.
    async fn with_a_code<T>(&self, from: &str, does: impl Future<Output = Result<T, No>>) -> Result<T, Status> {
        let _one = self.invites.at_once.acquire().await.expect("never closed");
        self.invites.may_try(from)?;
        let no_sooner = Instant::now() + NO_SOONER;
        match does.await {
            Ok(done) => Ok(done),
            Err(No::Said(status)) => Err(status),
            Err(No::NotGood) => {
                self.invites.missed(from);
                tokio::time::sleep_until(no_sooner).await;
                Err(not_good())
            }
        }
    }

    /// The invite of a code, if it is good now; or was taken by whoever has these two hashes.
    async fn good(&self, code: &str, by: Option<&RedeemRequest>) -> Result<sqlx::sqlite::SqliteRow, No> {
        let row = sqlx::query("SELECT * FROM invites WHERE hash = ?1")
            .bind(hash(code))
            .fetch_optional(&self.db.pool)
            .await
            .map_err(wrong)?;
        let row = row.ok_or(No::NotGood)?;
        let taken = row.get::<Option<i64>, _>("used_ms").is_some();
        let same = by.is_some_and(|r| {
            r.client_hash == row.get::<&str, _>("client_hash") && r.node_hash == row.get::<&str, _>("node_hash")
        });
        let over = row.get::<Option<i64>, _>("withdrawn_ms").is_some() || row.get::<i64, _>("expires_ms") <= now_ms();
        if over || taken && !same || !self.authz.is_person(row.get("person")) {
            return Err(No::NotGood);
        }
        Ok(row)
    }

    async fn redeemed(&self, r: &RedeemRequest, from: &str) -> Result<RedeemResponse, No> {
        let invite = self.good(&r.code, Some(r)).await?;
        let (id, kind) = (invite.get::<String, _>("id"), For::parse(invite.get("kind")));
        let (person, by): (String, String) = (invite.get("person"), invite.get("created_by"));
        let joined = |name: String| RedeemResponse { name, person: person.clone(), hub: self.invites.name.clone() };
        if invite.get::<Option<i64>, _>("used_ms").is_some() {
            return Ok(joined(invite.get("used_as")));
        }
        let made: Vec<(Kind, &str)> = match kind {
            For::Client => vec![(Kind::Client, &r.client_hash)],
            For::Machine => vec![(Kind::Client, &r.client_hash), (Kind::Node, &r.node_hash)],
            For::App => vec![(Kind::App, &r.client_hash)],
        };
        let odd = kind != For::Machine && !r.node_hash.is_empty() || r.client_hash == r.node_hash;
        if odd || !made.iter().all(|(_, h)| is_hash(h)) {
            return Err(No::Said(Status::invalid_argument("each secret comes as the SHA-256 of it, in hex")));
        }
        let name = Some(invite.get::<String, _>("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| r.name.clone());
        if !valid_name(&name) {
            return Err(No::Said(Status::invalid_argument("a name is letters, digits, - and _ only")));
        }
        let replaces: bool = invite.get("replaces");
        self.name_is_free(kind, &name, &person, replaces).await?;
        let name = if kind == For::App { crate::apps::new_id(&name) } else { name };
        let now = now_ms();
        let mut tx = self.db.pool.begin().await.map_err(wrong)?;
        if kind == For::App {
            sqlx::query(
                "INSERT INTO apps (id, name, person, may, created_ms, granted_ms, granted_by)
                 SELECT ?2, ?3, ?4, may, ?5, ?5, ?6 FROM app_invites WHERE invite = ?1",
            )
            .bind(&id)
            .bind(&name)
            .bind(crate::apps::name_in(&name))
            .bind(&person)
            .bind(now)
            .bind(&by)
            .execute(&mut *tx)
            .await
            .map_err(wrong)?;
        }
        let mut holders = Vec::new();
        for (kind, hash) in &made {
            let known: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM tokens WHERE hash = ?1)")
                .bind(hash)
                .fetch_one(&mut *tx)
                .await
                .map_err(wrong)?;
            if known {
                return Err(No::Said(Status::invalid_argument("this secret is in use: make a new one")));
            }
            let held = people::tokens_of(self, *kind).names().contains(&name);
            let holder = Holder {
                id: uuid::Uuid::new_v4().simple().to_string(),
                name: name.clone(),
                person: person.clone(),
                machine: made.len() > 1,
                waits: replaces && held,
                ..Default::default()
            };
            sqlx::query(
                "INSERT INTO tokens (id, kind, name, person, app, hash, bootstrap, created_ms, created_by, device)
                 VALUES (?1, ?2, ?3, ?4, '', ?5, 0, ?6, ?7, ?8)",
            )
            .bind(&holder.id)
            .bind(kind.as_str())
            .bind(&name)
            .bind(&person)
            .bind(hash)
            .bind(now)
            .bind(&by)
            .bind(if *kind == Kind::Client { invite.get::<&str, _>("device") } else { "" })
            .execute(&mut *tx)
            .await
            .map_err(wrong)?;
            sqlx::query("INSERT INTO invited (token, invite, machine, waits) VALUES (?1, ?2, ?3, ?4)")
                .bind(&holder.id)
                .bind(&id)
                .bind(holder.machine)
                .bind(holder.waits)
                .execute(&mut *tx)
                .await
                .map_err(wrong)?;
            holders.push((*kind, hash.to_string(), holder));
        }
        sqlx::query(
            "UPDATE invites SET used_ms = ?2, used_as = ?3, used_from = ?4, client_hash = ?5, node_hash = ?6 WHERE id = ?1",
        )
        .bind(&id)
        .bind(now)
        .bind(&name)
        .bind(from)
        .bind(&r.client_hash)
        .bind(&r.node_hash)
        .execute(&mut *tx)
        .await
        .map_err(wrong)?;
        tx.commit().await.map_err(wrong)?;
        for (kind, hash, holder) in holders {
            // One that waits is not what the name stands for yet.
            if !holder.waits {
                people::stands_for(&self.authz, kind, &holder).map_err(internal)?;
            }
            people::tokens_of(self, kind).insert(hash, holder);
        }
        if kind == For::App {
            crate::apps::tell(&self.db, &self.authz, &name).await.map_err(internal)?;
        }
        tracing::info!(invite = %id, kind = kind.as_str(), %name, %person, %from, "joined");
        Ok(joined(name))
    }

    /// The first use of a credential that was made in place of another: that one ends now, and not when this was made,
    /// as the machine may be off while its new identity is brought to it.
    pub(crate) async fn takes_over(&self, kind: Kind, id: &str) -> Result<(), Status> {
        let _changing = self.changing.lock().await;
        let tokens = people::tokens_of(self, kind);
        let holders = tokens.holders();
        let Some(new) = holders.iter().map(|(_, h)| h).find(|h| h.id == id && h.waits) else { return Ok(()) };
        let by: String = sqlx::query_scalar("SELECT created_by FROM tokens WHERE id = ?1")
            .bind(id)
            .fetch_one(&self.db.pool)
            .await
            .map_err(internal)?;
        for (_, old) in holders.iter().filter(|(_, h)| h.name == new.name && h.id != new.id) {
            people::revoke(self, &old.id, &by).await?;
        }
        sqlx::query("UPDATE invited SET waits = 0 WHERE token = ?1")
            .bind(id)
            .execute(&self.db.pool)
            .await
            .map_err(internal)?;
        tokens.waits_no_more(id);
        people::stands_for(&self.authz, kind, new).map_err(internal)?;
        tracing::info!(kind = kind.as_str(), name = %new.name, "a new identity is in use, and the old one is over");
        Ok(())
    }

    /// The invites that somebody may see, the latest first: an admin everybody's, and anybody else their own.
    pub(crate) async fn invites_for(&self, who: &Who) -> Result<Vec<Invited>, Status> {
        let all = self.authz.allows(who, "ManageTokens", Res::Hub, json!({}));
        if !all {
            self.authz.check(who, "ManageClients", Res::Person(who.person()), json!({}))?;
        }
        let rows = sqlx::query("SELECT i.*, a.may FROM invites i LEFT JOIN app_invites a ON a.invite = i.id WHERE ?1 OR person = ?2 ORDER BY created_ms DESC, id LIMIT 200")
            .bind(all)
            .bind(who.person())
            .fetch_all(&self.db.pool)
            .await
            .map_err(internal)?;
        let made: Vec<(String, String)> =
            sqlx::query_as("SELECT invite, token FROM invited").fetch_all(&self.db.pool).await.map_err(internal)?;
        let mut of: HashMap<String, Vec<String>> = HashMap::new();
        for (invite, token) in made {
            of.entry(invite).or_default().push(token);
        }
        let now = now_ms();
        let mut grants = HashMap::new();
        for r in &rows {
            if let Some(may) = r.get::<Option<&str>, _>("may") {
                let may = serde_json::from_str(may).map_err(internal)?;
                grants.insert(r.get::<String, _>("id"), self.as_granted(may).await?);
            }
        }
        let mut invite = |r: sqlx::sqlite::SqliteRow| {
            let (used, withdrawn): (Option<i64>, Option<i64>) = (r.get("used_ms"), r.get("withdrawn_ms"));
            let expires_ms: i64 = r.get("expires_ms");
            let state = match (used, withdrawn) {
                (Some(_), _) => invited::State::Taken,
                (_, Some(_)) => invited::State::Withdrawn,
                _ if expires_ms <= now => invited::State::Over,
                _ => invited::State::Open,
            };
            let id: String = r.get("id");
            Invited {
                kind: r.get("kind"),
                person: r.get("person"),
                name: r.get("name"),
                replaces: r.get("replaces"),
                by: people::as_told(self, who, r.get("created_by")),
                by_credential: r.get("by_token"),
                created_ms: r.get("created_ms"),
                expires_ms,
                state: state.into(),
                taken_ms: used.unwrap_or_default(),
                taken_as: r.get("used_as"),
                taken_from: r.get("used_from"),
                credentials: of.remove(&id).unwrap_or_default(),
                grant: grants.remove(&id),
                id,
            }
        };
        Ok(rows.into_iter().map(&mut invite).collect())
    }

    /// Takes an invite back that nobody took. What came of one is revoked by itself.
    pub(crate) async fn withdraw_invite(&self, who: &Who, id: &str) -> Result<(), Status> {
        let none = || Status::not_found("no such invite is open");
        let _changing = self.changing.lock().await;
        let person: Option<String> = sqlx::query_scalar("SELECT person FROM invites WHERE id = ?1")
            .bind(id)
            .fetch_optional(&self.db.pool)
            .await
            .map_err(internal)?;
        let person = person.ok_or_else(none)?;
        // Another's is not there for them.
        self.authz.check(who, "ManageClients", Res::Person(&person), json!({})).map_err(|_| none())?;
        let done = sqlx::query(
            "UPDATE invites SET withdrawn_ms = ?2 WHERE id = ?1 AND used_ms IS NULL AND withdrawn_ms IS NULL",
        )
        .bind(id)
        .bind(now_ms())
        .execute(&self.db.pool)
        .await
        .map_err(internal)?;
        if done.rows_affected() == 0 {
            return Err(none());
        }
        tracing::info!(invite = %id, by = %who.recorded(), "invite withdrawn");
        Ok(())
    }
}

impl Hub {
    /// Ends the invites that somebody made and nobody took.
    #[cfg(feature = "admin")]
    pub(crate) async fn end_invites_of(&self, who: &Who) -> Result<(), Status> {
        let _changing = self.changing.lock().await;
        for sql in [
            "UPDATE invites SET withdrawn_ms = ?2 WHERE created_by = ?1 AND used_ms IS NULL AND withdrawn_ms IS NULL",
            "DELETE FROM enrolments WHERE created_by = ?1 AND used_ms IS NULL AND created_ms < ?2",
        ] {
            sqlx::query(sql).bind(who.recorded()).bind(now_ms()).execute(&self.db.pool).await.map_err(internal)?;
        }
        Ok(())
    }
}

/// What a credential invited and what that did in turn, of what is not revoked yet.
pub(crate) async fn came_of(db: &crate::db::Db, token: &str) -> Result<Vec<String>, Status> {
    sqlx::query_scalar(
        "WITH RECURSIVE them(id) AS (
           SELECT v.token FROM invited v JOIN invites i ON i.id = v.invite WHERE i.by_token = ?1
           UNION SELECT v.token FROM invited v JOIN invites i ON i.id = v.invite JOIN them ON i.by_token = them.id
         ) SELECT t.id FROM tokens t JOIN them ON them.id = t.id WHERE t.revoked_ms IS NULL",
    )
    .bind(token)
    .fetch_all(&db.pool)
    .await
    .map_err(internal)
}
