//! The accounts sessions run under (ADR-0039, ADR-0103), one table of them and one loader. Their tokens,
//! from `claude setup-token`, are in the `--accounts` file, `<name> <token>` lines read at start, or were
//! added on the admin page and are sealed in the table (ADR-0082). Clients see names and dates, never a
//! token; the table keeps a fingerprint of each, so a renewed one under the same name is recognised.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::RwLock;

use anyhow::{Context, Result, bail};
use saarthi_proto::event::v2;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use tonic::Status;

use crate::authz::Authz;
use crate::db::Db;
use crate::node_service::{Hub, now_ms};
use crate::people::{SecretsKey, active_person, conflict, internal};
use crate::quotas::{Quota, Whom};
use crate::servers::{ANTHROPIC, Server, Servers};

/// A year, the life of a `setup-token` token, from when the hub first reads it.
pub const LIFETIME_MS: i64 = 365 * 24 * 3600 * 1000;

/// How long before expiry the reminder goes out.
pub const REMIND_MS: i64 = 30 * 24 * 3600 * 1000;

/// What a start calls the machine's own login, which no account may be called.
pub const LOCAL: &str = "local";

/// The secrets by account. Those added on the admin page come and go while the hub runs.
#[derive(Default)]
pub struct Accounts(RwLock<BTreeMap<String, Held>>);

#[derive(Clone)]
struct Held {
    secret: String,
    provider: String,
    /// It is from the file.
    file: bool,
}

/// An account's secret with where it goes, read as one: it may be given another of another provider under the same name, and a
/// secret alone would be sent to wherever the last one belonged.
pub enum Credential<'a> {
    Anthropic { token: String },
    At { server: &'a Server, key: String },
}

/// What an account of `provider` is, as the table has it.
fn kind(provider: &str) -> &'static str {
    if provider == ANTHROPIC { "oauth-token" } else { "api-key" }
}

/// What a secret is sealed beside: another provider's does not open under a hub that would send it to Anthropic (ADR-0108).
fn beside(name: &str, provider: &str) -> String {
    if provider == ANTHROPIC { name.into() } else { format!("{name}\n{provider}") }
}

// Never print a value, even in a debug log.
impl std::fmt::Debug for Accounts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.read().unwrap().keys()).finish()
    }
}

/// What the hub keeps of an account.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Account {
    pub name: String,
    pub provider: String,
    pub kind: String,
    /// Whose it is; the owner's, of one that the record has as nobody's.
    pub person: String,
    pub first_seen_ms: i64,
    /// 0 for a key that has no end that anybody said.
    pub expires_ms: i64,
    /// By hand; else a year after it was first seen, for a token.
    pub expiry_set: bool,
    /// Empty for the harness's own.
    pub default_model: String,
    /// Its quota as last heard, if ever.
    pub windows: Option<Windows>,
    /// People beside its owner.
    pub shared_with: Vec<String>,
}

/// An account's rate-limit windows as one `rate_limit_event` reported them (ADR-0042).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Windows {
    pub time_ms: i64,
    pub five_hour_pct: Option<f64>,
    pub five_hour_resets_s: Option<i64>,
    pub seven_day_pct: Option<f64>,
    pub seven_day_resets_s: Option<i64>,
}

/// What one window of an account said, from then until the next.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Reading {
    pub time_ms: i64,
    pub pct: i64,
    pub resets_s: Option<i64>,
    /// Whose answer brought it; empty for a probe's.
    pub session_id: String,
}

impl Accounts {
    /// Those of a file, before [`Self::load`] puts what the hub knows of them in force.
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut map: BTreeMap<String, Held> = BTreeMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, provider, token) = match line.split_whitespace().collect::<Vec<_>>()[..] {
                [name, token] => (name, ANTHROPIC, token),
                [name, provider, token] => (name, provider, token),
                _ => bail!("line {}: expected `<name> <token>`, or `<name> <provider> <key>`", n + 1),
            };
            if let Err(why) = valid_name(name) {
                bail!("line {}: {why}", n + 1);
            }
            if map.values().any(|h| h.secret == token) {
                bail!("line {}: the same token under two names", n + 1);
            }
            let held = Held { secret: token.into(), provider: provider.into(), file: true };
            if map.insert(name.to_string(), held).is_some() {
                bail!("line {}: {name} named twice", n + 1);
            }
        }
        Ok(Self(RwLock::new(map)))
    }

    /// At start: of the file's, the ones revoked from the admin page go, while the file has the same token under
    /// the name; those added on the page are opened with the key and put beside them, a name in both being the
    /// file's, whatever became of the page's; and the table is brought up to the tokens there are. Without the key the page's are left out, and
    /// said so, and so is one of a provider that the hub does not offer.
    pub async fn load(&self, db: &Db, key: Option<&SecretsKey>, authz: &Authz, servers: &Servers) -> Result<()> {
        let of = |name: &str| self.provider(name).unwrap_or_default();
        for (name, why) in self.names().iter().filter_map(|n| Some((n, servers.offers(&of(n)).err()?))) {
            // By its place in the line it may be the key, for a file that has the two the other way round.
            tracing::error!(%name, "an account of the file is left out: {}", why.replace(&of(name), "of that name"));
            self.remove(name);
        }
        let rows = sqlx::query(
            "SELECT name, provider, person, fingerprint, nonce, sealed, added_ms, revoked_ms FROM accounts",
        )
        .fetch_all(&db.pool)
        .await?;
        for r in &rows {
            let (name, print): (String, String) = (r.get("name"), r.get("fingerprint"));
            let revoked = r.get::<Option<i64>, _>("revoked_ms").is_some();
            if let Some(token) = self.secret(&name) {
                if r.get::<Option<i64>, _>("added_ms").is_some() {
                    db.is_the_files(&name).await?;
                } else if revoked && fingerprint(&token) == print {
                    self.remove(&name);
                }
                continue;
            }
            if let Err(why) = valid_name(&name) {
                tracing::error!(%name, "an account added on the admin page is left out: {why}");
                continue;
            }
            let (Some(nonce), Some(sealed)) =
                (r.get::<Option<Vec<u8>>, _>("nonce"), r.get::<Option<Vec<u8>>, _>("sealed"))
            else {
                continue;
            };
            let provider: String = r.get("provider");
            if let Err(why) = servers.offers(&provider) {
                tracing::error!(%name, "an account added on the admin page is left out: {why}");
                continue;
            }
            let Some(key) = key else {
                tracing::warn!(%name, "an account added on the admin page is left out: the hub has no --secrets-key-file");
                continue;
            };
            match key.open(&beside(&name, &provider), &nonce, &sealed) {
                Ok(token) => self.insert(&name, &provider, &token),
                Err(e) => {
                    tracing::error!(%name, error = %format!("{e:#}"), "an account added on the admin page is left out")
                }
            }
        }
        db.sync_accounts(&self.told(), now_ms()).await?;
        tell(db, authz, "").await
    }

    fn secret(&self, name: &str) -> Option<String> {
        self.0.read().unwrap().get(name).map(|h| h.secret.clone())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.read().unwrap().contains_key(name)
    }

    /// None too for one of a provider that is not known, whose secret goes nowhere.
    pub fn credential<'a>(&self, name: &str, servers: &'a Servers) -> Option<Credential<'a>> {
        let Held { secret, provider, .. } = self.0.read().unwrap().get(name)?.clone();
        if provider == ANTHROPIC {
            return Some(Credential::Anthropic { token: secret });
        }
        servers.get(&provider).map(|server| Credential::At { server, key: secret })
    }

    pub fn provider(&self, name: &str) -> Option<String> {
        self.0.read().unwrap().get(name).map(|h| h.provider.clone())
    }

    /// Every name with its provider and its secret's fingerprint.
    fn told(&self) -> Vec<(String, String, String)> {
        let one = |(n, h): (&String, &Held)| (n.clone(), h.provider.clone(), fingerprint(&h.secret));
        self.0.read().unwrap().iter().map(one).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.0.read().unwrap().keys().cloned().collect()
    }

    fn is_the_files(&self, name: &str) -> bool {
        self.0.read().unwrap().get(name).is_some_and(|h| h.file)
    }

    fn insert(&self, name: &str, provider: &str, secret: &str) {
        let held = Held { secret: secret.into(), provider: provider.into(), file: false };
        self.0.write().unwrap().insert(name.to_string(), held);
    }

    pub fn remove(&self, name: &str) -> bool {
        self.0.write().unwrap().remove(name).is_some()
    }
}

/// Whether an account may be called so, else why not.
fn valid_name(name: &str) -> Result<(), &'static str> {
    if !crate::people::valid_name(name) {
        return Err("a name is letters, digits, - and _ only");
    }
    if name == LOCAL {
        return Err("no account may be called local, which is a machine's own login");
    }
    Ok(())
}

/// The first 16 hex digits of the token's SHA-256: enough to tell a renewed token from the
/// old one, nothing to recover it from.
fn fingerprint(token: &str) -> String {
    let hash = Sha256::digest(token.as_bytes());
    hash.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The windows the hub keeps of those a session or a probe reported; none when it told neither.
pub fn windows(said: &v2::Windows, time_ms: i64) -> Option<Windows> {
    let get = |name: &str| said.windows.iter().find(|w| w.name == name);
    let (five, seven) = (get("five_hour"), get("seven_day"));
    let out = Windows {
        time_ms,
        five_hour_pct: five.and_then(|w| w.used_pct),
        five_hour_resets_s: five.and_then(|w| w.resets_s),
        seven_day_pct: seven.and_then(|w| w.used_pct),
        seven_day_resets_s: seven.and_then(|w| w.resets_s),
    };
    (out.five_hour_pct.is_some() || out.seven_day_pct.is_some()).then_some(out)
}

/// What the owner is called, as a column: whose an account of the file's is, which has nobody's name.
macro_rules! owner {
    () => {
        "coalesce((SELECT name FROM owner), 'owner') AS owner"
    };
}

/// Tells the policies whose an account is, or each, and with whom it is shared.
pub(crate) async fn tell(db: &Db, authz: &Authz, name: &str) -> Result<()> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT name, person, (SELECT json_group_array(person) FROM shares WHERE account = name) FROM accounts WHERE ?1 IN ('', name)",
    )
    .bind(name)
    .fetch_all(&db.pool)
    .await?;
    for (name, person, with) in rows {
        let person = if person.is_empty() { authz.owner().into() } else { person };
        authz.set_account_of(&name, &person, &serde_json::from_str::<Vec<String>>(&with)?)?;
    }
    Ok(())
}

/// Shares an account with a person, or no more: it holds from their next request.
pub(crate) async fn share(hub: &Hub, name: &str, person: &str, ends: bool, by: &str) -> Result<(), Status> {
    let _changing = hub.changing.lock().await;
    let mut tell_first = false;
    if ends {
        let done = sqlx::query("DELETE FROM shares WHERE account = ?1 AND person = ?2")
            .bind(name)
            .bind(person)
            .execute(&hub.db.pool)
            .await
            .map_err(internal)?;
        if done.rows_affected() == 0 {
            return Err(Status::not_found(format!("{name} is not shared with {person}")));
        }
    } else {
        if hub.authz.owner_of(&format!("account:{name}")) == person {
            return Err(Status::invalid_argument(format!("{name} is {person}'s own")));
        }
        if !active_person(hub, person).await? {
            return Err(Status::not_found(format!("no person {person}")));
        }
        let new = sqlx::query("INSERT OR IGNORE INTO shares (account, person, since_ms, by) VALUES (?1, ?2, ?3, ?4)")
            .bind(name)
            .bind(person)
            .bind(now_ms())
            .bind(by)
            .execute(&hub.db.pool)
            .await
            .map_err(internal)?;
        tell_first = new.rows_affected() > 0;
    }
    tell(&hub.db, &hub.authz, name).await.map_err(internal)?;
    hub.live.tell(crate::live::News::Rights);
    tracing::info!(account = %name, %person, %ends, %by, "sharing changed");
    if ends {
        // How much of it was theirs goes with it: only once the policies have heard, as what waits at the limit is let go by
        // this, and has to be refused then.
        for q in hub.db.quotas().await.map_err(internal)? {
            if q.account == name && matches!(&q.whom, Whom::Person(p) if p == person) {
                hub.quotas.remove(&q.id).await.map_err(internal)?;
            }
        }
        say_shared_no_more(hub, name, &[person.into()]).await;
    } else if tell_first {
        // A quota is set before the account is shared, so what they may use is known.
        let quotas = hub.db.quotas().await.map_err(internal)?;
        let theirs = |q: &&Quota| q.account == name && matches!(&q.whom, Whom::Person(p) if p == person);
        hub.notifier.shared(name, person, &hub.authz.owner_of(&format!("account:{name}")), quotas.iter().find(theirs));
    }
    Ok(())
}

/// Tells people that an account is shared with them no more, those who have a session under it: it stops at its next
/// request. Nobody else has anything to do about it.
pub(crate) async fn say_shared_no_more(hub: &Hub, account: &str, people: &[String]) {
    if people.is_empty() {
        return;
    }
    let live = crate::db::Filter { ended: Some(false), ..Default::default() };
    let sessions = match hub.db.sessions(&live).await {
        Ok(all) => all,
        Err(e) => return tracing::warn!(error = %format!("{e:#}"), "who is under an account could not be read"),
    };
    for person in people {
        let theirs: Vec<_> =
            sessions.iter().filter(|s| s.account == account && hub.authz.whose(s) == *person).collect();
        hub.notifier.shared_no_more(account, person, &theirs);
    }
}

fn account(r: &SqliteRow) -> Account {
    let first_seen_ms: i64 = r.get("first_seen_ms");
    let set: Option<i64> = r.get("expires_ms");
    Account {
        name: r.get("name"),
        expires_ms: set.unwrap_or(if r.get::<&str, _>("kind") == "api-key" { 0 } else { first_seen_ms + LIFETIME_MS }),
        provider: r.get("provider"),
        kind: r.get("kind"),
        person: Some(r.get::<String, _>("person")).filter(|p| !p.is_empty()).unwrap_or_else(|| r.get("owner")),
        first_seen_ms,
        expiry_set: set.is_some(),
        default_model: r.get("default_model"),
        windows: r.get::<Option<i64>, _>("windows_ms").map(|time_ms| Windows {
            time_ms,
            five_hour_pct: r.get("five_hour_pct"),
            five_hour_resets_s: r.get("five_hour_resets_s"),
            seven_day_pct: r.get("seven_day_pct"),
            seven_day_resets_s: r.get("seven_day_resets_s"),
        }),
        shared_with: Vec::new(),
    }
}

impl Db {
    /// Brings the table up to the tokens the hub holds: a new name is first seen now; a known name whose
    /// fingerprint changed has a renewed token, first seen now, with its hand-set expiry, reminder and usage
    /// cleared and its revocation over. Names it holds no more keep their rows.
    async fn sync_accounts(&self, held: &[(String, String, String)], now_ms: i64) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for (name, provider, fp) in held {
            sqlx::query(
                "INSERT INTO accounts (name, fingerprint, first_seen_ms, provider, kind) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (name) DO UPDATE SET
                   -- Another provider's models are others.
                   default_model = CASE provider WHEN excluded.provider THEN default_model ELSE '' END,
                   provider = excluded.provider, kind = excluded.kind,
                   fingerprint = excluded.fingerprint, first_seen_ms = excluded.first_seen_ms,
                   expires_ms = NULL, reminded_ms = NULL, windows_ms = NULL,
                   five_hour_pct = NULL, five_hour_resets_s = NULL,
                   seven_day_pct = NULL, seven_day_resets_s = NULL, revoked_ms = NULL, revoked_by = NULL
                 WHERE accounts.fingerprint <> excluded.fingerprint OR accounts.provider <> excluded.provider",
            )
            .bind(name)
            .bind(fp)
            .bind(now_ms)
            .bind(provider)
            .bind(kind(provider))
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The file has an account by the name of one that was added on the admin page: it is nobody's of there any more, and
    /// shared with nobody.
    async fn is_the_files(&self, name: &str) -> Result<()> {
        sqlx::query("DELETE FROM shares WHERE account = ?1").bind(name).execute(&self.pool).await?;
        sqlx::query(
            "UPDATE accounts SET person = '', nonce = NULL, sealed = NULL, added_ms = NULL, added_by = NULL,
               revoked_ms = NULL, revoked_by = NULL WHERE name = ?1",
        )
        .bind(name)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// What is kept of these, in the order given (the names the hub holds now).
    pub async fn accounts(&self, names: &[String]) -> Result<Vec<Account>> {
        let mut out = Vec::new();
        for name in names {
            let row = sqlx::query(concat!("SELECT *, ", owner!(), " FROM accounts WHERE name = ?1"))
                .bind(name)
                .fetch_optional(&self.pool)
                .await?;
            let with = sqlx::query_scalar("SELECT person FROM shares WHERE account = ?1 ORDER BY person");
            let shared_with = with.bind(name).fetch_all(&self.pool).await?;
            out.extend(row.as_ref().map(|r| Account { shared_with, ..account(r) }));
        }
        Ok(out)
    }

    /// Sets an account's default model (ADR-0079), empty to clear; false when there is no such account.
    pub async fn set_account_model(&self, name: &str, model: &str) -> Result<bool> {
        let done = sqlx::query("UPDATE accounts SET default_model = ?2 WHERE name = ?1")
            .bind(name)
            .bind(model)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// An account's default model; empty when it has none or the hub has no record of it.
    pub async fn account_model(&self, name: &str) -> Result<String> {
        let model: Option<String> = sqlx::query_scalar("SELECT default_model FROM accounts WHERE name = ?1")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(model.unwrap_or_default())
    }

    /// Sets (or with None clears) an account's expiry by hand, and lets its reminder go out
    /// again for the new date; false when there is no such account.
    pub async fn set_account_expiry(&self, name: &str, expires_ms: Option<i64>) -> Result<bool> {
        let done = sqlx::query("UPDATE accounts SET expires_ms = ?2, reminded_ms = NULL WHERE name = ?1")
            .bind(name)
            .bind(expires_ms)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Claims the expiry reminder of an account due one by `now_ms`: true once, when it is
    /// within `REMIND_MS` of expiring and has not been reminded for this date.
    pub async fn claim_expiry_reminder(&self, name: &str, now_ms: i64) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE accounts SET reminded_ms = ?2
             WHERE name = ?1 AND reminded_ms IS NULL AND (kind <> 'api-key' OR expires_ms IS NOT NULL)
               AND coalesce(expires_ms, first_seen_ms + ?3) - ?4 <= ?2",
        )
        .bind(name)
        .bind(now_ms)
        .bind(LIFETIME_MS)
        .bind(REMIND_MS)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Records the windows that an answer to a session under an account told of, or a probe's to none; older reports
    /// than the one stored are ignored.
    pub async fn record_account_windows(&self, name: &str, session_id: &str, w: &Windows) -> Result<()> {
        sqlx::query(
            "UPDATE accounts SET windows_ms = ?2, five_hour_pct = ?3, five_hour_resets_s = ?4,
               seven_day_pct = ?5, seven_day_resets_s = ?6
             WHERE name = ?1 AND coalesce(windows_ms, 0) <= ?2",
        )
        .bind(name)
        .bind(w.time_ms)
        .bind(w.five_hour_pct)
        .bind(w.five_hour_resets_s)
        .bind(w.seven_day_pct)
        .bind(w.seven_day_resets_s)
        .execute(&self.pool)
        .await?;
        for (window, pct, resets_s) in
            [("five_hour", w.five_hour_pct, w.five_hour_resets_s), ("seven_day", w.seven_day_pct, w.seven_day_resets_s)]
        {
            let Some(pct) = pct else { continue };
            sqlx::query(
                "INSERT OR REPLACE INTO readings (account, window, time_ms, pct, resets_s, session_id)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6 WHERE NOT EXISTS (
                   SELECT 1 FROM (SELECT pct, resets_s FROM readings WHERE account = ?1 AND window = ?2 AND time_ms <= ?3
                                  ORDER BY time_ms DESC LIMIT 1) WHERE pct = ?4 AND resets_s IS ?5)",
            )
            .bind(name)
            .bind(window)
            .bind(w.time_ms)
            .bind(pct.round() as i64)
            .bind(resets_s)
            .bind(session_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// The course of an account's `five_hour` or `seven_day` window from `since_ms` until `until_ms`: what it said at
    /// the first, and each change after it. One of two answers at once may tell of less than the other did.
    pub async fn course(&self, account: &str, window: &str, since_ms: i64, until_ms: i64) -> Result<Vec<Reading>> {
        Ok(sqlx::query_as(
            "SELECT time_ms, pct, resets_s, session_id FROM readings
             WHERE account = ?1 AND window = ?2 AND time_ms < ?4
               AND time_ms >= coalesce((SELECT max(time_ms) FROM readings
                                        WHERE account = ?1 AND window = ?2 AND time_ms <= ?3), ?3)
             ORDER BY time_ms",
        )
        .bind(account)
        .bind(window)
        .bind(since_ms)
        .bind(until_ms)
        .fetch_all(&self.pool)
        .await?)
    }
}

/// How the keys of other providers begin, by what is written of them. A key of theirs would go to Anthropic with each request.
const OTHERS: [(&str, &str); 8] = [
    ("sk-proj-", "OpenAI"),
    ("sk-svcacct-", "OpenAI"),
    ("sk-admin-", "OpenAI"),
    ("sk-or-", "OpenRouter"),
    ("AIza", "Google"),
    ("AQ.", "Google"),
    ("gsk_", "Groq"),
    ("xai-", "xAI"),
];

/// An account added on the admin page, its token sealed, for a person; needs the key.
pub async fn add(hub: &Hub, name: &str, provider: &str, token: &str, person: &str, by: &str) -> Result<(), Status> {
    let provider = if provider.is_empty() { ANTHROPIC } else { provider };
    hub.servers.offers(provider).map_err(Status::invalid_argument)?;
    let theirs = provider == ANTHROPIC;
    let Some(key) = &hub.secrets_key else {
        return Err(Status::failed_precondition("the hub has no --secrets-key-file to keep an account's token under"));
    };
    valid_name(name).map_err(Status::invalid_argument)?;
    let token = token.trim();
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        let what = if theirs { "the token `claude setup-token` printed" } else { "the key that the server asks for" };
        return Err(Status::invalid_argument(format!("paste {what}")));
    }
    if let (true, Some((_, whose))) = (theirs, OTHERS.iter().find(|(begins, _)| token.starts_with(begins))) {
        return Err(Status::invalid_argument(format!(
            "that is a key of {whose}'s, and an account is Claude's: paste the token `claude setup-token` printed"
        )));
    }
    let _changing = hub.changing.lock().await;
    if !active_person(hub, person).await? {
        return Err(Status::not_found(format!("no person {person}")));
    }
    if hub.accounts.has(name) {
        return Err(conflict(format!("the hub has an account named {name}")));
    }
    let (nonce, sealed) = key.seal(&beside(name, provider), token);
    let now = now_ms();
    hub.db
        .sync_accounts(&[(name.to_string(), provider.to_string(), fingerprint(token))], now)
        .await
        .map_err(internal)?;
    sqlx::query(
        "UPDATE accounts SET person = ?2, nonce = ?3, sealed = ?4, added_ms = ?5, added_by = ?6, revoked_ms = NULL,
           revoked_by = NULL WHERE name = ?1",
    )
    .bind(name)
    .bind(person)
    .bind(nonce)
    .bind(sealed)
    .bind(now)
    .bind(by)
    .execute(&hub.db.pool)
    .await
    .map_err(internal)?;
    hub.accounts.insert(name, provider, token);
    tell(&hub.db, &hub.authz, name).await.map_err(internal)?;
    tracing::info!(%name, %provider, %person, %by, "account added");
    Ok(())
}

/// Stops relaying under an account: the token of one added on the page is forgotten; one of the file's is
/// revoked until the file has another token under the name.
pub async fn revoke(hub: &Hub, name: &str, by: &str) -> Result<(), Status> {
    let _changing = hub.changing.lock().await;
    if !hub.accounts.has(name) {
        return Err(Status::not_found(format!("no account named {name}")));
    }
    sqlx::query("UPDATE accounts SET revoked_ms = ?2, revoked_by = ?3, nonce = NULL, sealed = NULL WHERE name = ?1")
        .bind(name)
        .bind(now_ms())
        .bind(by)
        .execute(&hub.db.pool)
        .await
        .map_err(internal)?;
    let had: Vec<String> = sqlx::query_scalar("DELETE FROM shares WHERE account = ?1 RETURNING person")
        .bind(name)
        .fetch_all(&hub.db.pool)
        .await
        .map_err(internal)?;
    hub.accounts.remove(name);
    tell(&hub.db, &hub.authz, name).await.map_err(internal)?;
    say_shared_no_more(hub, name, &had).await;
    tracing::info!(%name, %by, "account revoked");
    Ok(())
}

/// What the admin page lists of the accounts: those the hub holds, then those revoked. `bootstrap` is one of the
/// file's.
pub async fn list(hub: &Hub) -> Result<Vec<Value>, Status> {
    let rows = sqlx::query(concat!("SELECT *, ", owner!(), " FROM accounts ORDER BY revoked_ms IS NOT NULL, name"))
        .fetch_all(&hub.db.pool)
        .await
        .map_err(internal)?;
    let there = |r: &&SqliteRow| {
        hub.accounts.has(&r.get::<String, _>("name")) || r.get::<Option<i64>, _>("revoked_ms").is_some()
    };
    let one = |r: &SqliteRow| {
        let a = account(r);
        let live = hub.accounts.has(&a.name);
        let file =
            if live { hub.accounts.is_the_files(&a.name) } else { r.get::<Option<i64>, _>("added_ms").is_none() };
        json!({
            "name": a.name, "provider": a.provider, "kind": a.kind, "person": if file { hub.authz.owner().to_string() } else { a.person }, "bootstrap": file,
            "created_ms": r.get::<Option<i64>, _>("added_ms").filter(|_| !file),
            "created_by": r.get::<Option<String>, _>("added_by").filter(|_| !file),
            "revoked_ms": r.get::<Option<i64>, _>("revoked_ms").filter(|_| !live),
            "revoked_by": r.get::<Option<String>, _>("revoked_by").filter(|_| !live),
        })
    };
    Ok(rows.iter().filter(there).map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_refuses_what_would_be_ambiguous() {
        let t = Accounts::parse("# accounts\nwork  sk-a\n\npersonal sk-b\n").unwrap();
        assert_eq!(t.secret("work").as_deref(), Some("sk-a"));
        assert_eq!(t.names(), ["personal", "work"]);
        assert_eq!(fingerprint("sk-a").len(), 16);
        assert_ne!(fingerprint("sk-a"), fingerprint("sk-b"));
        assert!(!format!("{t:?}").contains("sk-"));
        for bad in ["work", "a b sk-c d", "a sk-t\na sk-u", "a sk-t\nb sk-t", "wo/rk sk-t", "local sk-t"] {
            let why = Accounts::parse(bad).unwrap_err().to_string();
            assert!(!why.contains("sk-"), "{why}");
        }
    }

    #[tokio::test]
    async fn a_renewed_token_starts_its_year_again_and_reminds_once_per_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let fp = |n: &str, f: &str| vec![(n.to_string(), ANTHROPIC.to_string(), f.to_string())];
        db.sync_accounts(&fp("work", "aaaa"), 1_000).await.unwrap();
        // The same token at the next start: nothing changes.
        db.sync_accounts(&fp("work", "aaaa"), 2_000).await.unwrap();
        let t = &db.accounts(&["work".into(), "gone".into()]).await.unwrap()[0];
        assert_eq!((t.first_seen_ms, t.expires_ms), (1_000, 1_000 + LIFETIME_MS));
        assert_eq!(
            (t.provider.as_str(), t.kind.as_str(), t.person.as_str()),
            ("anthropic", "oauth-token", crate::authz::OWNER)
        );

        let due = 1_000 + LIFETIME_MS - REMIND_MS;
        assert!(!db.claim_expiry_reminder("work", due - 1).await.unwrap(), "not yet");
        assert!(db.claim_expiry_reminder("work", due).await.unwrap(), "a month before");
        assert!(!db.claim_expiry_reminder("work", due + 1).await.unwrap(), "once");
        // A new date by hand: reminded again when that one is near.
        assert!(db.set_account_expiry("work", Some(due + REMIND_MS + 10)).await.unwrap());
        assert!(!db.claim_expiry_reminder("work", due).await.unwrap());
        assert!(db.claim_expiry_reminder("work", due + 10).await.unwrap());

        let w = Windows { time_ms: 50, five_hour_pct: Some(4.0), ..Default::default() };
        db.record_account_windows("work", "", &w).await.unwrap();
        let older = Windows { time_ms: 40, five_hour_pct: Some(99.0), ..Default::default() };
        db.record_account_windows("work", "", &older).await.unwrap();
        assert_eq!(db.accounts(&["work".into()]).await.unwrap()[0].windows, Some(w));

        // Renewed: a new fingerprint under the name starts over, its hand-set date and
        // usage gone.
        db.sync_accounts(&fp("work", "bbbb"), 9_000).await.unwrap();
        let t = &db.accounts(&["work".into()]).await.unwrap()[0];
        assert_eq!((t.first_seen_ms, t.expires_ms, t.expiry_set), (9_000, 9_000 + LIFETIME_MS, false));
        assert_eq!(t.windows, None);
        assert!(!db.set_account_expiry("nope", None).await.unwrap());
    }

    /// A row for each whole percent and each window anew, whichever window it is and however often it is told.
    #[tokio::test]
    async fn what_an_account_s_windows_said_is_kept_as_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let said = async |account: &str, session: &str, time_ms, five: (f64, i64), seven: f64| {
            let w = Windows {
                time_ms,
                five_hour_pct: Some(five.0),
                five_hour_resets_s: Some(five.1),
                seven_day_pct: Some(seven),
                seven_day_resets_s: Some(700),
            };
            db.record_account_windows(account, session, &w).await.unwrap();
        };
        said("work", "a", 10, (4.0, 100), 1.0).await;
        said("work", "b", 11, (4.0, 100), 1.0).await;
        said("work", "b", 12, (5.0, 100), 1.0).await;
        said("home", "h", 13, (50.0, 90), 9.0).await;
        // Late, and of when it said so already.
        said("work", "a", 11, (4.0, 100), 1.0).await;
        said("work", "a", 20, (0.0, 200), 2.0).await;
        said("work", "", 21, (0.4, 200), 2.0).await;
        let course = async |window: &str, since, until| {
            let all = db.course("work", window, since, until).await.unwrap();
            all.into_iter().map(|r| (r.time_ms, r.pct, r.resets_s, r.session_id)).collect::<Vec<_>>()
        };
        let row = |at, pct, resets, of: &str| (at, pct, Some(resets), of.to_string());
        let five = [row(10, 4, 100, "a"), row(12, 5, 100, "b"), row(20, 0, 200, "a")];
        assert_eq!(course("five_hour", 0, i64::MAX).await, five);
        assert_eq!(course("seven_day", 0, i64::MAX).await, [row(10, 1, 700, "a"), row(20, 2, 700, "a")]);
        // What stood when it began is part of it.
        assert_eq!(course("five_hour", 11, 20).await, five[..2]);
        assert_eq!(course("five_hour", 30, 40).await, five[2..]);
        // A renewed token takes none of it back, nor what is swept.
        db.sweep(i64::MAX / 2).await.unwrap();
        assert_eq!(course("five_hour", 0, i64::MAX).await, five);
    }

    /// One of the file's stays revoked while the file has the same token, and is there again with another.
    #[tokio::test]
    async fn a_revocation_holds_for_the_token_it_was_of() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let authz = Authz::new(crate::authz::DEFAULT_POLICIES, [], []).unwrap();
        let start = async |text: &str| {
            let accounts = Accounts::parse(text).unwrap();
            accounts.load(&db, None, &authz, &Default::default()).await.unwrap();
            accounts.names()
        };
        assert_eq!(start("work sk-a\nhome sk-h").await, ["home", "work"]);
        sqlx::query("UPDATE accounts SET revoked_ms = 5, revoked_by = 'me' WHERE name = 'work'")
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(start("work sk-a\nhome sk-h").await, ["home"]);
        assert_eq!(start("work sk-new\nhome sk-h").await, ["home", "work"]);
        assert_eq!(start("work sk-new").await, ["work"]);
    }

    /// A key at a server of one's own is one of that server's and of nobody else's.
    #[tokio::test]
    async fn an_account_at_a_server_is_there_with_its_server_alone() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let authz = Authz::new(crate::authz::DEFAULT_POLICIES, [], []).unwrap();
        let servers = Servers::parse(crate::servers::tests::FILE).unwrap();
        let key = SecretsKey::parse(&"ab".repeat(32)).unwrap();
        let there = async |text: &str, servers: &Servers| {
            let accounts = Accounts::parse(text).unwrap();
            accounts.load(&db, Some(&key), &authz, servers).await.unwrap();
            accounts.names()
        };
        let file = "work sk-a\nmine qwen sk-q\nkey openai sk-o";
        assert_eq!(there(file, &servers).await, ["mine", "work"]);
        assert_eq!(there(file, &Servers::default()).await, ["work"], "nowhere to send it");
        let mine = &db.accounts(&["mine".into()]).await.unwrap()[0];
        assert_eq!((mine.provider.as_str(), mine.kind.as_str(), mine.expires_ms), ("qwen", "api-key", 0));
        assert!(!db.claim_expiry_reminder("mine", i64::MAX / 2).await.unwrap(), "no end that anybody said");
        db.set_account_model("mine", "qwen4-35b-a3b").await.unwrap();
        // The same words as a token of Claude's: its model was the server's.
        assert_eq!(there("mine sk-q", &servers).await, ["mine"]);
        let mine = &db.accounts(&["mine".into()]).await.unwrap()[0];
        assert_eq!((mine.provider.as_str(), mine.default_model.as_str()), ("anthropic", ""));

        // One of the page's, which a hub of 0.31 would send to Anthropic if it could open it.
        let (nonce, sealed) = key.seal(&beside("page", "qwen"), "sk-p");
        assert!(key.open("page", &nonce, &sealed).is_err());
        sqlx::query(
            "INSERT INTO accounts (name, provider, kind, person, fingerprint, first_seen_ms, nonce, sealed, added_ms)
             VALUES ('page', 'qwen', 'api-key', '', 'x', 1, ?1, ?2, 1)",
        )
        .bind(nonce)
        .bind(sealed)
        .execute(&db.pool)
        .await
        .unwrap();
        assert_eq!(there("", &servers).await, ["page"]);
        assert!(there("", &Servers::default()).await.is_empty());
    }

    async fn with_a_page(db: &Db, name: &str, person: &str, token: &str) -> SecretsKey {
        let key = SecretsKey::parse(&"ab".repeat(32)).unwrap();
        let (nonce, sealed) = key.seal(name, token);
        sqlx::query(
            "INSERT INTO accounts (name, person, fingerprint, first_seen_ms, nonce, sealed, added_ms, added_by)
             VALUES (?1, ?2, ?3, 1, ?4, ?5, 1, 'me')",
        )
        .bind(name)
        .bind(person)
        .bind(fingerprint(token))
        .bind(nonce)
        .bind(sealed)
        .execute(&db.pool)
        .await
        .unwrap();
        key
    }

    /// `local` is a machine's own login, wherever an account called so comes from.
    #[tokio::test]
    async fn an_account_of_the_record_called_local_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let authz = Authz::new(crate::authz::DEFAULT_POLICIES, [], []).unwrap();
        let key = with_a_page(&db, "local", "ana", "sk-ana").await;
        with_a_page(&db, "team", "ana", "sk-team").await;
        let accounts = Accounts::parse("").unwrap();
        accounts.load(&db, Some(&key), &authz, &Default::default()).await.unwrap();
        assert_eq!(accounts.names(), ["team"]);
    }

    /// An account that was Ana's on the admin page, revoked there, whose name and even token the file has later, is the
    /// file's: it is served, and nothing of Ana's is on it by which it would go when she does.
    #[tokio::test]
    async fn the_files_account_owes_nothing_to_one_of_the_page_by_its_name() {
        for token in ["sk-ana", "sk-new"] {
            let dir = tempfile::tempdir().unwrap();
            let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
            let authz = Authz::new(crate::authz::DEFAULT_POLICIES, [], []).unwrap();
            let key = with_a_page(&db, "team", "ana", "sk-ana").await;
            sqlx::query("UPDATE accounts SET revoked_ms = 5, revoked_by = 'me', nonce = NULL, sealed = NULL")
                .execute(&db.pool)
                .await
                .unwrap();
            for _ in 0..2 {
                let accounts = Accounts::parse(&format!("team {token}")).unwrap();
                accounts.load(&db, Some(&key), &authz, &Default::default()).await.unwrap();
                assert_eq!(accounts.names(), ["team"], "{token}");
            }
            let left: (String, Option<i64>, Option<String>, Option<i64>) =
                sqlx::query_as("SELECT person, added_ms, added_by, revoked_ms FROM accounts")
                    .fetch_one(&db.pool)
                    .await
                    .unwrap();
            assert_eq!(left, (String::new(), None, None, None), "{token}");
        }
    }
}
