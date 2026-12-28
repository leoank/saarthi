//! The hub's record: SQLite in WAL mode through sqlx, schema in `migrations/`. Queries are
//! checked at run time, so building needs no database.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use saarthi_proto::control::v2::{Bounds, Cursor, LastTurn};
use saarthi_proto::event::v1::{HealthSample, Launch, Metric, PendingKind, PendingRequest, Session, SessionStatus};
use saarthi_proto::event::v2::{self, Caps, CloseReason, RequestClosed, RequestKind, Spent, Unanswered, Unfollowed};
use saarthi_proto::ids::is_id;
use saarthi_proto::prost::Message;
use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteRow};

/// A node as the hub records it.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct NodeRow {
    pub id: String,
    pub name: String,
    pub version: String,
    pub last_seen_ms: i64,
    /// The account its spawned sessions run under when none is picked; empty for its
    /// own login.
    pub default_account: String,
    /// The tailnet its link last came over, empty for plain TCP (ADR-0048).
    pub tailnet: String,
    /// Who that tailnet said the caller was: `host (login)`.
    pub tailnet_peer: String,
    /// The app it is embedded in, `client:<name>`; empty for a person's machine.
    pub app: String,
}

/// A session's one id, for one the hub starts; a node makes such for one it finds.
pub fn new_session_id() -> String {
    format!("s_{}", &uuid::Uuid::new_v4().simple().to_string()[..24])
}

/// How many refusals the hub keeps (phase PHS-20261126-f3e51h item 11).
pub const KEPT_REFUSALS: i64 = 10_000;

#[derive(Clone)]
pub struct Db {
    pub(crate) pool: SqlitePool,
    /// The sessions deleted from a client, by node and id (ADR-0065).
    pub(crate) deleted: std::sync::Arc<std::sync::RwLock<std::collections::HashSet<(String, String)>>>,
    /// Since when the hub hears a node as things happen: from its link on, or the last it said that was old. One
    /// that is not linked has none. What is not heard of is no silence.
    hearing: std::sync::Arc<std::sync::RwLock<std::collections::HashMap<String, i64>>>,
    /// What the record has not itself: whose a session is, for the rules that label it.
    pub(crate) people: std::sync::Arc<std::sync::OnceLock<crate::labels::People>>,
}

/// How old an event is, at least, that tells of a time in which the hub did not hear its node.
pub(crate) const LATE_MS: i64 = 60_000;

impl Db {
    /// Whether there is a record at `path`, for a hub that is to serve it: where there is none it begins an empty one, and
    /// says so, but not beside a move that was cut or still runs.
    pub fn there(path: &Path) -> Result<bool> {
        let there = path.exists();
        let part = crate::migrate::beside(path, ".part");
        if !there && part.exists() {
            bail!(
                "there is no {}, but a {}: the move of the old record was cut, or still runs. Run `saarthi-hub migrate-v1` \
                 to its end, then start the hub",
                path.display(),
                part.display()
            );
        }
        Ok(there)
    }

    pub async fn open(path: &Path) -> Result<Self> {
        // Every conversation is in it: a new one is this user's alone, and SQLite makes what lies beside it alike. One that is
        // there stays as its owner has it.
        let mut new = std::fs::OpenOptions::new();
        std::os::unix::fs::OpenOptionsExt::mode(new.write(true).create_new(true), 0o600);
        if let Err(e) = new.open(path)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(e).with_context(|| format!("opening {}", path.display()));
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            // Where SQLite ends a transaction by itself, as on a full disk, the connection still counts it as open and
            // begins no other: a new one is made in its place.
            .before_acquire(|c, _| Box::pin(async move { Ok(!sqlx::Connection::is_in_transaction(c)) }))
            .connect_with(options)
            .await
            .with_context(|| format!("opening {}", path.display()))?;
        // The record from before events v2 is read once, into a new file.
        let before: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pragma_table_info('events') WHERE name = 'payload')")
                .fetch_one(&pool)
                .await?;
        if before {
            bail!(
                "{0} is an older hub's: with the hub stopped, run `saarthi-hub migrate-v1 {0} <new file>` and start the hub on the new file",
                path.display()
            );
        }
        sqlx::migrate!("./migrations").run(&pool).await.map_err(|e| match e {
            sqlx::migrate::MigrateError::VersionMissing(_) => anyhow::anyhow!(
                "{} was last written by a newer hub, and this one of {} cannot read it: start that hub or a later one, or \
                 put back the copy of it from before the upgrade",
                path.display(),
                env!("CARGO_PKG_VERSION")
            ),
            e => anyhow::Error::new(e).context("migrating"),
        })?;
        let deleted: Vec<(String, String)> =
            sqlx::query_as("SELECT node_id, session_id FROM deleted_sessions").fetch_all(&pool).await?;
        let deleted = std::sync::Arc::new(std::sync::RwLock::new(deleted.into_iter().collect()));
        Ok(Self { pool, deleted, hearing: Default::default(), people: Default::default() })
    }

    /// The hub hears a node from `since_ms` on, or with none no more.
    pub fn hears(&self, node_id: &str, since_ms: Option<i64>) {
        let mut hearing = self.hearing.write().expect("the hearing lock");
        match since_ms {
            Some(at) => hearing.insert(node_id.into(), at),
            None => hearing.remove(node_id),
        };
    }

    /// Since when the hub hears a node, if it does.
    pub fn hears_since(&self, node_id: &str) -> Option<i64> {
        self.hearing.read().expect("the hearing lock").get(node_id).copied()
    }

    /// An event of `time_ms` came from a node at `now_ms`: an old one was said while the hub did not hear.
    pub(crate) fn heard(&self, node_id: &str, time_ms: i64, now_ms: i64) {
        if now_ms - time_ms > LATE_MS && self.hears_since(node_id).is_some() {
            self.hears(node_id, Some(now_ms));
        }
    }

    /// Writes what is in the `-wal` into the file and leaves nothing beside it, once what is under way is
    /// done; nothing can be asked of it afterwards.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// The node's id, created on first registration, and the highest seq stored for it.
    pub async fn register_node(&self, name: &str, version: &str, now_ms: i64) -> Result<(String, u64)> {
        let id: String = sqlx::query_scalar(
            "INSERT INTO nodes (id, name, version, first_seen_ms, last_seen_ms) VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (name) DO UPDATE SET version = excluded.version, last_seen_ms = excluded.last_seen_ms
             RETURNING id",
        )
        .bind(uuid::Uuid::new_v4().simple().to_string())
        .bind(name)
        .bind(version)
        .bind(now_ms)
        .fetch_one(&self.pool)
        .await?;
        let last: i64 =
            sqlx::query_scalar("SELECT last_seq FROM nodes WHERE id = ?1").bind(&id).fetch_one(&self.pool).await?;
        Ok((id, last as u64))
    }

    /// Records the app a node is embedded in, `client:<name>`, or none (phase item 16).
    pub async fn set_node_app(&self, node_id: &str, app: &str) -> Result<()> {
        sqlx::query("UPDATE nodes SET app = ?2 WHERE id = ?1").bind(node_id).bind(app).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn touch_node(&self, node_id: &str, now_ms: i64) -> Result<()> {
        sqlx::query("UPDATE nodes SET last_seen_ms = ?2 WHERE id = ?1")
            .bind(node_id)
            .bind(now_ms)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The node that a session is on, or is about to be started on, and who launched it.
    pub async fn launched_by(&self, session_id: &str) -> Result<Option<(String, String)>> {
        let of = sqlx::query_as(
            "SELECT node_id, launched_by FROM sessions WHERE id = ?1
             UNION ALL SELECT node_id, launched_by FROM launches WHERE session_id = ?1 LIMIT 1",
        );
        Ok(of.bind(session_id).fetch_optional(&self.pool).await?)
    }

    /// Which of the hub's accounts served the API answer `request_id` (item 22), and of which session.
    pub async fn record_answer_account(
        &self,
        request_id: &str,
        node_id: &str,
        session_id: &str,
        account: &str,
        time_ms: i64,
    ) -> Result<()> {
        sqlx::query(
            "INSERT OR IGNORE INTO answer_accounts (request_id, node_id, session_id, account, time_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(request_id)
        .bind(node_id)
        .bind(session_id)
        .bind(account)
        .bind(time_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A node's health samples since a time, oldest first.
    pub async fn health_since(&self, node_id: &str, since_ms: i64) -> Result<Vec<HealthSample>> {
        let rows: Vec<(i64, String, f64)> = sqlx::query_as(
            "SELECT time_ms, metric, value FROM health WHERE node_id = ?1 AND time_ms >= ?2
             ORDER BY time_ms, metric",
        )
        .bind(node_id)
        .bind(since_ms)
        .fetch_all(&self.pool)
        .await?;
        let mut samples: Vec<HealthSample> = Vec::new();
        for (time_ms, name, value) in rows {
            if samples.last().is_none_or(|s| s.time_ms != time_ms) {
                samples.push(HealthSample { time_ms, metrics: Vec::new() });
            }
            let last = samples.last_mut().expect("pushed above");
            last.metrics.push(Metric { name, value });
        }
        Ok(samples)
    }

    /// Whether a node may speak of the session called `id` (ADR-0110): one that the record has as its own, or as nobody's
    /// yet. Whatever a node says beside a session's id is held to this, or to a row that it finds by both.
    pub(crate) async fn may_name(&self, node_id: &str, id: &str) -> Result<bool> {
        may_name(&mut *self.pool.acquire().await?, node_id, id).await
    }

    /// The one id of a session its node calls `s.id`: the one the hub has for the harness's session,
    /// deleted or not, when the node lost its state; else what the node says, unless another
    /// session has it, as where a state directory was copied to a second machine. One that has no id of its harness's yet
    /// could not be told that it is called otherwise: with another machine's it is refused.
    pub async fn session_id(&self, node_id: &str, s: &Session) -> Result<String> {
        let may_name = self.may_name(node_id, &s.id).await?;
        if s.harness_session.is_empty() {
            anyhow::ensure!(may_name && !s.id.is_empty(), "the session is another machine's, or has no id");
            return Ok(s.id.clone());
        }
        let known: Option<String> = sqlx::query_scalar(KNOWN_AS)
            .bind(node_id)
            .bind(&s.harness)
            .bind(&s.harness_session)
            .fetch_optional(&self.pool)
            .await?;
        if let Some(id) = known {
            if is_id(&id) {
                return Ok(id);
            }
            // One that a hub before 0.32 took as it was said is shown to nobody: the session is another from here on, and
            // what the old one has stays by itself. A deleted one stays deleted.
            let there = sqlx::query("UPDATE sessions SET harness_session = '' WHERE node_id = ?1 AND id = ?2")
                .bind(node_id)
                .bind(&id)
                .execute(&self.pool)
                .await?;
            if there.rows_affected() == 0 {
                return Ok(id);
            }
        }
        let taken: bool = sqlx::query_scalar(
            // The row of one the hub has only written down, or had events of, waits for this.
            "SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1 AND NOT (node_id = ?2 AND harness_session = ''))
             OR EXISTS (SELECT 1 FROM deleted_sessions WHERE session_id = ?1)",
        )
        .bind(&s.id)
        .bind(node_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(if taken || !may_name || s.id.is_empty() { new_session_id() } else { s.id.clone() })
    }

    /// Stores a session; true when this update ends a session the hub had as live, which
    /// is when a person is told it ended (ADR-0029).
    pub async fn store_session(&self, node_id: &str, s: &Session) -> Result<bool> {
        if self.is_deleted(node_id, &s.id) {
            return Ok(false);
        }
        // One with no harness is there only for the events that came before it.
        let known: Option<(Option<i64>, String, String)> = sqlx::query_as(
            "SELECT ended_ms, cwd, harness_session FROM sessions WHERE node_id = ?1 AND id = ?2 AND harness <> ''",
        )
        .bind(node_id)
        .bind(&s.id)
        .fetch_optional(&self.pool)
        .await?;
        // One told of from its transcript alone, of which this hub knows more.
        if known.as_ref().is_some_and(|(_, _, own)| !own.is_empty()) && s.from_records {
            return Ok(false);
        }
        let just_ended = s.ended_ms.is_some() && matches!(known, Some((None, ..)));
        let mut s = s.clone();
        if known.is_none() {
            // A node that was killed before it reported one that it made knows it by its transcript alone, which does
            // not say what it runs under: that is as it was written down before the node was asked.
            let begun: Option<(String, String, String)> = sqlx::query_as(
                "SELECT account, profile, permission_mode FROM launches WHERE node_id = ?1 AND session_id = ?2
                 UNION ALL SELECT account, profile, permission_mode FROM sessions WHERE node_id = ?1 AND id = ?2",
            )
            .bind(node_id)
            .bind(&s.id)
            .fetch_optional(&self.pool)
            .await?;
            let (account, profile, mode) = begun.unwrap_or_default();
            for (is, begun) in [(&mut s.account, account), (&mut s.profile, profile), (&mut s.permission_mode, mode)] {
                if is.is_empty() {
                    *is = begun;
                }
            }
        }
        let done = sqlx::query(
            "INSERT INTO sessions (node_id, id, harness, cwd, transcript_path, launch, pid, account_label, status,
                                   started_ms, ended_ms, profile, account, launched_by, labels, permission_mode, prompt_suggestion, background_tasks, harness_session, caps, at_dialog,
                                   bounds, lent)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                     COALESCE((SELECT launched_by FROM launches WHERE node_id = ?1 AND session_id = ?2),
                              'node:' || COALESCE((SELECT name FROM nodes WHERE id = ?1), '')),
                     COALESCE((SELECT labels FROM launches WHERE node_id = ?1 AND session_id = ?2), '{}'), ?14, ?15, ?16, ?17, ?18, ?19,
                     COALESCE((SELECT bounds FROM launches WHERE node_id = ?1 AND session_id = ?2), X''),
                     COALESCE((SELECT lent FROM launches WHERE node_id = ?1 AND session_id = ?2), '[]'))
             ON CONFLICT (id) DO UPDATE SET
               harness = excluded.harness, harness_session = excluded.harness_session, cwd = excluded.cwd, transcript_path = excluded.transcript_path,
               launch = excluded.launch, pid = excluded.pid, account_label = excluded.account_label,
               status = excluded.status, started_ms = excluded.started_ms, ended_ms = excluded.ended_ms,
               profile = excluded.profile,
               account = CASE WHEN excluded.account <> '' THEN excluded.account
                                   ELSE account END,
               permission_mode = CASE WHEN excluded.permission_mode <> '' THEN excluded.permission_mode
                                      ELSE permission_mode END,
               prompt_suggestion = excluded.prompt_suggestion,
               launched_by = CASE WHEN launched_by = '' THEN excluded.launched_by ELSE launched_by END,
               labels = CASE WHEN launched_by = '' THEN excluded.labels ELSE labels END,
               bounds = CASE WHEN launched_by = '' THEN excluded.bounds ELSE bounds END,
               lent = CASE WHEN launched_by = '' THEN excluded.lent ELSE lent END,
               background_tasks = excluded.background_tasks, at_dialog = excluded.at_dialog,
               work = iif(excluded.ended_ms IS NULL, work, ''), waits = waits AND excluded.ended_ms IS NULL,
               caps = CASE WHEN length(excluded.caps) > 0 THEN excluded.caps ELSE caps END
             WHERE node_id = excluded.node_id",
            // account is set by `set_session_account` when the hub starts or resumes
            // the session, or reported by the node for one started at its terminal under a
            // token (ADR-0046); kept when a restarted node reports the session without one.
            // launched_by is the hub's alone (ADR-0082): set once, from `record_launch` or as
            // the node's, whatever the node reports; so are the labels, set from the launch.
        )
        .bind(node_id)
        .bind(&s.id)
        .bind(&s.harness)
        .bind(&s.cwd)
        .bind(&s.transcript_path)
        .bind(s.launch().as_str_name())
        .bind(s.pid as i64)
        .bind(&s.account_label)
        .bind(s.status().as_str_name())
        .bind(s.started_ms)
        .bind(s.ended_ms)
        .bind(&s.profile)
        .bind(&s.account)
        .bind(&s.permission_mode)
        .bind(&s.prompt_suggestion)
        .bind(encode_tasks(&s.background_tasks))
        .bind(&s.harness_session)
        .bind(s.caps.as_ref().map(|c| c.encode_to_vec()).unwrap_or_default())
        .bind(s.at_dialog)
        .execute(&self.pool)
        .await?;
        anyhow::ensure!(done.rows_affected() == 1, "the session is another machine's");
        // A token the node reports (started at its terminal, or switched there): from the
        // session's start when it is the first the hub knows, else from now.
        let first = known.is_none();
        if known.is_none_or(|(_, cwd, _)| cwd != s.cwd) {
            self.index_title(&s.id).await?;
        }
        let at = if first { s.started_ms } else { crate::node_service::now_ms() };
        self.note_account(node_id, &s.id, &s.account, at).await?;
        // Labelled by the rules for where it began (ADR-0088), once, when first stored.
        if first {
            sqlx::query("DELETE FROM launches WHERE node_id = ?1 AND session_id = ?2")
                .bind(node_id)
                .bind(&s.id)
                .execute(&self.pool)
                .await?;
            let place = crate::labels::Place { node: node_id.into(), cwd: s.cwd.clone(), ..Default::default() };
            Self::began_in(&mut *self.pool.acquire().await?, &s.id, &place).await?;
            self.label_by_rules(&s.id).await?;
        }
        Ok(just_ended)
    }

    pub async fn store_health(&self, node_id: &str, h: &HealthSample) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for m in &h.metrics {
            sqlx::query("INSERT INTO health (node_id, time_ms, metric, value) VALUES (?1, ?2, ?3, ?4)")
                .bind(node_id)
                .bind(h.time_ms)
                .bind(&m.name)
                .bind(m.value)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The requests the hub has open of a node that no longer holds them, as it says when it registers:
    /// each with its session. How they ended is unknown.
    pub async fn requests_gone(&self, node_id: &str, held: &[PendingRequest]) -> Result<Vec<(String, String)>> {
        let open: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, session_id FROM requests WHERE node_id = ?1 AND closed_ms IS NULL AND asked_by = ''",
        )
        .bind(node_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(open.into_iter().filter(|(id, _)| !held.iter().any(|p| p.id == *id)).collect())
    }

    /// Who decided a request and how, for the fact that closes it.
    pub async fn record_resolution(&self, id: &str, by: &str, decision: &str) -> Result<()> {
        let mut c = self.pool.acquire().await?;
        crate::record::decided(&mut c, id, by, decision).await
    }

    /// The open request `id` on a node, if there is one.
    pub async fn open_pending(&self, node_id: &str, id: &str) -> Result<Option<PendingRequest>> {
        let row = sqlx::query(
            "SELECT id, session_id, kind, tool, input, created_ms FROM requests
             WHERE node_id = ?1 AND id = ?2 AND closed_ms IS NULL",
        )
        .bind(node_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| pending_from_row(&r)))
    }

    /// A request, open or closed. One that was decided is closed, though that may not have been said yet.
    pub async fn request(&self, id: &str) -> Result<Option<Asked>> {
        let row = sqlx::query(
            "SELECT node_id, session_id, input, closed_ms IS NOT NULL OR decision <> '' AS over, reason, by, decision
             FROM requests WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| Asked {
            node: r.get("node_id"),
            session: r.get("session_id"),
            input: r.get("input"),
            closed: r.get::<bool, _>("over").then(|| RequestClosed {
                id: id.into(),
                reason: CloseReason::from_str_name(r.get("reason")).unwrap_or(CloseReason::Resolved).into(),
                by: r.get("by"),
                decision: r.get("decision"),
            }),
        }))
    }

    /// Every open request, oldest first, with its node id. One that was decided is none, though its node may not have
    /// said yet that it is closed: whoever decided it is not asked again.
    pub async fn open_pendings(&self) -> Result<Vec<(String, PendingRequest)>> {
        let rows = sqlx::query(
            "SELECT node_id, id, session_id, kind, tool, input, created_ms FROM requests
             WHERE closed_ms IS NULL AND decision = '' ORDER BY created_ms",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(|r| (r.get("node_id"), pending_from_row(r))).collect())
    }

    /// The sessions with a request open, each with whose.
    pub async fn asking(&self) -> Result<HashMap<String, Asker>> {
        let all: Vec<(String, bool)> = sqlx::query_as(
            "SELECT session_id, max(asked_by = '') FROM requests
             WHERE closed_ms IS NULL AND decision = '' GROUP BY session_id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(all.into_iter().map(|(id, agent)| (id, if agent { Asker::Agent } else { Asker::App })).collect())
    }

    /// Every node's record.
    pub async fn nodes(&self) -> Result<Vec<NodeRow>> {
        Ok(sqlx::query_as(
            "SELECT id, name, version, last_seen_ms, default_account, tailnet, tailnet_peer, app
             FROM nodes ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// One node's record.
    pub async fn node(&self, node_id: &str) -> Result<Option<NodeRow>> {
        Ok(sqlx::query_as(
            "SELECT id, name, version, last_seen_ms, default_account, tailnet, tailnet_peer, app
             FROM nodes WHERE id = ?1",
        )
        .bind(node_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Records the tailnet a node's link came over and who the tailnet says the caller is
    /// (ADR-0048); both empty for a link over plain TCP. Recorded, not checked.
    pub async fn set_node_tailnet(&self, node_id: &str, tailnet: &str, peer: &str) -> Result<()> {
        sqlx::query("UPDATE nodes SET tailnet = ?2, tailnet_peer = ?3 WHERE id = ?1")
            .bind(node_id)
            .bind(tailnet)
            .bind(peer)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The id of the node registered under `name`, if it ever registered.
    pub async fn node_id(&self, name: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT id FROM nodes WHERE name = ?1").bind(name).fetch_optional(&self.pool).await?)
    }

    /// The account that a harness's sessions run under on a node when none is picked; empty for its own login.
    pub async fn default_account(&self, node_id: &str, harness: &str) -> Result<String> {
        let sql = match harness {
            CLAUDE => "SELECT default_account FROM nodes WHERE id = ?1 AND ?2 <> ''",
            _ => "SELECT account FROM node_accounts WHERE node_id = ?1 AND harness = ?2",
        };
        let name: Option<String> =
            sqlx::query_scalar(sql).bind(node_id).bind(harness).fetch_optional(&self.pool).await?;
        Ok(name.unwrap_or_default())
    }

    /// Those of a node's other harnesses, each with its account.
    pub async fn default_accounts(&self, node_id: &str) -> Result<HashMap<String, String>> {
        let all = sqlx::query_as("SELECT harness, account FROM node_accounts WHERE node_id = ?1").bind(node_id);
        Ok(all.fetch_all(&self.pool).await?.into_iter().collect())
    }

    /// Sets one of them; false when there is no such node.
    pub async fn set_default_account(&self, node_id: &str, harness: &str, name: &str) -> Result<bool> {
        let sql = match (harness, name) {
            (CLAUDE, _) => "UPDATE nodes SET default_account = ?3 WHERE id = ?1 AND ?2 <> ''",
            (_, "") => "DELETE FROM node_accounts WHERE node_id = ?1 AND harness = ?2 AND ?3 = ''",
            _ => {
                "INSERT OR REPLACE INTO node_accounts (node_id, harness, account) SELECT id, ?2, ?3 FROM nodes WHERE id = ?1"
            }
        };
        let done = sqlx::query(sql).bind(node_id).bind(harness).bind(name).execute(&self.pool).await?;
        Ok(done.rows_affected() == 1 || (name.is_empty() && self.node(node_id).await?.is_some()))
    }

    /// Records who launched session `id` on the node (ADR-0082), its labels and the account, profile and mode
    /// of `begun`, before the node is asked to start it; a session the node reported already, as its own, takes
    /// who and the labels too.
    pub async fn record_launch(
        &self,
        node_id: &str,
        id: &str,
        launched_by: &str,
        labels: &std::collections::HashMap<String, String>,
        held: &Held,
        begun: &Session,
    ) -> Result<()> {
        let labels = serde_json::to_string(labels)?;
        let (bounds, lent) = (held.bounds.encode_to_vec(), serde_json::to_string(&held.lent)?);
        sqlx::query(
            "INSERT OR REPLACE INTO launches (node_id, session_id, launched_by, labels, bounds, lent, account, profile,
                 permission_mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .bind(node_id)
        .bind(id)
        .bind(launched_by)
        .bind(&labels)
        .bind(&bounds)
        .bind(&lent)
        .bind(&begun.account)
        .bind(&begun.profile)
        .bind(&begun.permission_mode)
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "UPDATE sessions SET launched_by = ?3, labels = ?4, bounds = ?5, lent = ?6
             WHERE node_id = ?1 AND id = ?2 AND launched_by LIKE 'node:%'",
        )
        .bind(node_id)
        .bind(id)
        .bind(launched_by)
        .bind(&labels)
        .bind(&bounds)
        .bind(&lent)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The same of a session that its node started without the hub: before the node reports it as at a start, and once
    /// after, beside the labels that its directory gave it. With who launched it goes whether that is one who decides on labels.
    pub(crate) async fn begun_there(
        &self,
        node_id: &str,
        id: &str,
        (launched_by, decides): (&str, bool),
        labels: &HashMap<String, String>,
        held: &Held,
        begun: &Session,
    ) -> Result<Told> {
        let setter = crate::labels::Setter::launcher(launched_by);
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        anyhow::ensure!(may_name(&mut tx, node_id, id).await?, "the session is another machine's");
        // Of one that is deleted nothing is taken any more: its labels are what its use is counted by.
        let deleted: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM deleted_sessions WHERE node_id = ?1 AND session_id = ?2)")
                .bind(node_id)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        if deleted {
            return Ok(Told::Not);
        }
        // One that was started by way of the hub has all of it from there.
        let there: Option<String> =
            sqlx::query_scalar("SELECT launched_by FROM sessions WHERE node_id = ?1 AND id = ?2 AND harness <> ''")
                .bind(node_id)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(by) = there else {
            let known: Option<String> =
                sqlx::query_scalar("SELECT launched_by FROM launches WHERE node_id = ?1 AND session_id = ?2")
                    .bind(node_id)
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            drop(tx);
            if known.is_some_and(|by| by != launched_by) {
                return Ok(Told::Not);
            }
            self.note_setter(id, labels, &setter, decides).await?;
            self.record_launch(node_id, id, launched_by, labels, held, begun).await?;
            return Ok(Told::Before);
        };
        if by != format!("node:{}", launched_by.split_once(':').map_or("", |(_, name)| name)) {
            return Ok(Told::Not);
        }
        Self::add_labels(&mut tx, id, labels, &setter, decides).await?;
        sqlx::query("UPDATE sessions SET launched_by = ?3, bounds = ?4, lent = ?5 WHERE node_id = ?1 AND id = ?2")
            .bind(node_id)
            .bind(id)
            .bind(launched_by)
            .bind(held.bounds.encode_to_vec())
            .bind(serde_json::to_string(&held.lent)?)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Told::After)
    }

    /// Takes back that a session was launched, which came to nothing.
    pub async fn forget_launch(&self, node_id: &str, id: &str) -> Result<()> {
        sqlx::query(
            "DELETE FROM label_sources WHERE session_id = ?1 AND NOT EXISTS (SELECT 1 FROM sessions WHERE id = ?1)",
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        sqlx::query("DELETE FROM launches WHERE node_id = ?1 AND session_id = ?2")
            .bind(node_id)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// How many sessions each launched.
    pub async fn launched(&self) -> Result<Vec<(String, i64)>> {
        Ok(sqlx::query_as("SELECT launched_by, COUNT(*) FROM sessions GROUP BY launched_by")
            .fetch_all(&self.pool)
            .await?)
    }

    /// The stored policies (phase item 8), by id: id, text, when and by whom last set.
    pub async fn policies(&self) -> Result<Vec<(String, String, i64, String)>> {
        let rows = sqlx::query("SELECT id, text, updated_ms, updated_by FROM policies ORDER BY id")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(|r| (r.get("id"), r.get("text"), r.get("updated_ms"), r.get("updated_by"))).collect())
    }

    pub async fn set_policy(&self, id: &str, text: &str, now_ms: i64, by: &str) -> Result<()> {
        sqlx::query("INSERT OR REPLACE INTO policies (id, text, updated_ms, updated_by) VALUES (?1, ?2, ?3, ?4)")
            .bind(id)
            .bind(text)
            .bind(now_ms)
            .bind(by)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Records a refused call, keeping the latest [`KEPT_REFUSALS`].
    pub async fn record_refusal(&self, r: &crate::authz::Refusal) -> Result<()> {
        let id = sqlx::query(
            "INSERT INTO refusals (time_ms, principal, action, resource, reason) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(r.time_ms)
        .bind(&r.principal)
        .bind(&r.action)
        .bind(&r.resource)
        .bind(&r.reason)
        .execute(&self.pool)
        .await?
        .last_insert_rowid();
        sqlx::query("DELETE FROM refusals WHERE id <= ?1").bind(id - KEPT_REFUSALS).execute(&self.pool).await?;
        Ok(())
    }

    /// Refusals newest first, at most `limit`, those before id `before` when it is not 0.
    pub async fn refusals(&self, before: i64, limit: i64) -> Result<Vec<(i64, crate::authz::Refusal)>> {
        let rows = sqlx::query(
            "SELECT id, time_ms, principal, action, resource, reason FROM refusals WHERE ?1 = 0 OR id < ?1 ORDER BY id DESC LIMIT ?2",
        )
        .bind(before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| {
                let refusal = crate::authz::Refusal {
                    time_ms: r.get("time_ms"),
                    principal: r.get("principal"),
                    action: r.get("action"),
                    resource: r.get("resource"),
                    reason: r.get("reason"),
                };
                (r.get("id"), refusal)
            })
            .collect())
    }

    /// Whether there was one to delete.
    pub async fn delete_policy(&self, id: &str) -> Result<bool> {
        let done = sqlx::query("DELETE FROM policies WHERE id = ?1").bind(id).execute(&self.pool).await?;
        Ok(done.rows_affected() > 0)
    }

    /// Records the token the hub started, resumed or switched a session under, and when
    /// (ADR-0086).
    pub async fn set_session_account(&self, node_id: &str, id: &str, name: &str) -> Result<()> {
        sqlx::query("UPDATE sessions SET account = ?3 WHERE node_id = ?1 AND id = ?2")
            .bind(node_id)
            .bind(id)
            .bind(name)
            .execute(&self.pool)
            .await?;
        self.note_account(node_id, id, name, crate::node_service::now_ms()).await
    }

    /// Adds a row to the session's account history when `name` is not the token it last ran
    /// under; its first row dates from `at_ms`. The machine's own login (empty) gets a row only
    /// after a hub token, so a session that never ran under one has none.
    async fn note_account(&self, node_id: &str, id: &str, name: &str, at_ms: i64) -> Result<()> {
        let last: Option<(String,)> = sqlx::query_as(
            "SELECT account FROM session_accounts WHERE node_id = ?1 AND session_id = ?2
             ORDER BY from_ms DESC, rowid DESC LIMIT 1",
        )
        .bind(node_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        match &last {
            Some((t,)) if t == name => return Ok(()),
            None if name.is_empty() => return Ok(()),
            _ => {}
        }
        sqlx::query("INSERT INTO session_accounts (node_id, session_id, account, from_ms) VALUES (?1, ?2, ?3, ?4)")
            .bind(node_id)
            .bind(id)
            .bind(name)
            .bind(at_ms)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A session's accounts over its life, oldest first: each token and the time it took
    /// over (ADR-0086).
    pub async fn session_accounts(&self, node_id: &str, id: &str) -> Result<Vec<(String, i64)>> {
        Ok(sqlx::query_as(
            "SELECT account, from_ms FROM session_accounts WHERE node_id = ?1 AND session_id = ?2
             ORDER BY from_ms, rowid",
        )
        .bind(node_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// The sessions that `filter` keeps, the oldest first.
    pub async fn sessions(&self, filter: &Filter) -> Result<Vec<Session>> {
        let sql = match filter.ended {
            Some(false) => {
                concat!("SELECT * FROM sessions s WHERE ", filter_sql!(), live_sql!(), " ORDER BY started_ms")
            }
            _ => concat!("SELECT * FROM sessions s WHERE ", filter_sql!(), " ORDER BY started_ms"),
        };
        let rows = sqlx::query(sql).bind(filter.json()).fetch_all(&self.pool).await?;
        let mut sessions: Vec<Session> = rows.iter().map(session_from).collect();
        self.with_agents(&mut sessions).await?;
        Ok(sessions)
    }

    /// Sessions started before `before_ms`, newest first, at most `limit`, each with its first prompt and
    /// its token totals by model: only those that ever had a line, since one without (a tool's throwaway
    /// run that kept none) has no conversation to show or resume.
    pub async fn history(
        &self,
        before_ms: i64,
        limit: i64,
        filter: &Filter,
    ) -> Result<Vec<(Session, String, Vec<Spent>)>> {
        let rows = sqlx::query(concat!(
            "SELECT * FROM sessions s WHERE ",
            filter_sql!(),
            " AND started_ms < ?2 AND lines > 0 AND harness <> '' ORDER BY started_ms DESC LIMIT ?3"
        ))
        .bind(filter.json())
        .bind(before_ms)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(|r| (session_from(r), r.get("first_prompt"), spent(r.get("usage")))).collect())
    }

    /// A page of the sessions that `filter` keeps, newest first and from the one after `after` on, a start and an id: those that
    /// live, and of those that ended the ones that said anything.
    pub async fn page(&self, filter: &Filter, after: Option<(i64, &str)>, limit: u32) -> Result<Vec<Known>> {
        let (started_ms, id) = after.unwrap_or((i64::MAX, ""));
        let rows = sqlx::query(concat!("SELECT * FROM sessions s WHERE ", filter_sql!(), page_sql!()))
            .bind(filter.json())
            .bind(started_ms)
            .bind(id)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        self.known(rows).await
    }

    /// Of the sessions that [`Self::page`] has for `filter`, or with words to find [`Self::search`], what they are counted
    /// by: no more of a session is read than that. Each with its repository.
    pub(crate) async fn to_count(&self, filter: &Filter, text: &str) -> Result<Vec<(Session, String)>> {
        let words = match (text.trim().is_empty(), crate::search::fts_query(text)) {
            (true, _) => None,
            (false, None) => return Ok(Vec::new()),
            (false, words) => words,
        };
        macro_rules! sql {
            ($which:literal) => {
                concat!(
                    "SELECT s.id, s.node_id, s.launched_by, s.ended_ms, s.labels, coalesce(p.remote, '') AS remote
                     FROM sessions s LEFT JOIN session_places p ON p.session_id = s.id
                     WHERE s.harness <> '' AND ",
                    filter_sql!(),
                    $which
                )
            };
        }
        let rows = match words {
            None => sqlx::query(sql!(" AND (s.ended_ms IS NULL OR s.lines > 0)")).bind(filter.json()),
            Some(words) => sqlx::query(sql!(
                " AND s.n IN (SELECT rowid >> 32 FROM search_text WHERE search_text MATCH ?2
                              UNION SELECT rowid FROM search_title WHERE search_title MATCH ?2)"
            ))
            .bind(filter.json())
            .bind(words),
        };
        let of = |r: &SqliteRow| {
            let s = Session {
                id: r.get("id"),
                node_id: r.get("node_id"),
                launched_by: r.get("launched_by"),
                ended_ms: r.get("ended_ms"),
                labels: serde_json::from_str(r.get("labels")).unwrap_or_default(),
                ..Default::default()
            };
            (s, r.get("remote"))
        };
        Ok(rows.fetch_all(&self.pool).await?.iter().map(of).collect())
    }

    /// The sessions of these ids, in no order.
    pub async fn sessions_of(&self, ids: &[String]) -> Result<Vec<Known>> {
        let rows =
            sqlx::query("SELECT * FROM sessions WHERE harness <> '' AND id IN (SELECT value FROM json_each(?1))")
                .bind(serde_json::to_string(ids)?)
                .fetch_all(&self.pool)
                .await?;
        self.known(rows).await
    }

    /// The number of the session that the hub heard of last.
    pub async fn sessions_before(&self, n: i64) -> Result<Vec<(i64, Session)>> {
        let rows = sqlx::query("SELECT * FROM sessions WHERE n < ?1 ORDER BY n DESC LIMIT 50").bind(n);
        let of = |r: &SqliteRow| (r.get("n"), session_from(r));
        Ok(rows.fetch_all(&self.pool).await?.iter().map(of).collect())
    }

    /// Those that it heard of after this one; none, when it was deleted since. A hub of 0.30 gave the number that a session
    /// has here, and 0 is before all.
    pub async fn sessions_after(&self, mark: &str) -> Result<Vec<Session>> {
        let after = "SELECT * FROM sessions WHERE n > coalesce((SELECT n FROM sessions WHERE id = ?1),
                         CASE WHEN ?1 GLOB '[0-9]*' THEN CAST(?1 AS INTEGER) END)";
        Ok(sqlx::query(after).bind(mark).fetch_all(&self.pool).await?.iter().map(session_from).collect())
    }

    async fn known(&self, rows: Vec<SqliteRow>) -> Result<Vec<Known>> {
        let mut known: Vec<Known> = rows.iter().map(known_from).collect();
        let mut sessions: Vec<Session> = known.iter_mut().map(|k| std::mem::take(&mut k.session)).collect();
        self.with_agents(&mut sessions).await?;
        known.iter_mut().zip(sessions).for_each(|(k, s)| k.session = s);
        let labels: Vec<_> = known.iter().map(|k| (k.session.id.as_str(), &k.session.labels)).collect();
        let (mut sources, mut remotes) = (self.layers_of(&labels).await?, self.remotes_of(&labels).await?);
        for k in &mut known {
            k.sources = sources.remove(&k.session.id).unwrap_or_default();
            k.remote = remotes.remove(&k.session.id).unwrap_or_default();
        }
        let by = |k: &Known| k.session.launched_by.strip_prefix("session:").map(str::to_string);
        let starters: Vec<String> = known.iter().filter_map(by).collect();
        if !starters.is_empty() {
            let rows = sqlx::query("SELECT * FROM sessions WHERE id IN (SELECT value FROM json_each(?1))")
                .bind(serde_json::to_string(&starters)?)
                .fetch_all(&self.pool)
                .await?;
            let there: HashMap<String, Session> = rows.iter().map(session_from).map(|s| (s.id.clone(), s)).collect();
            for k in &mut known {
                k.starter = by(k).and_then(|id| there.get(&id).cloned()).map(Box::new);
            }
        }
        Ok(known)
    }

    /// Keeps what a session was lent now too.
    pub async fn set_lent(&self, id: &str, lent: &[String]) -> Result<()> {
        sqlx::query("UPDATE sessions SET lent = ?2 WHERE id = ?1")
            .bind(id)
            .bind(serde_json::to_string(lent)?)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Where a session stands: its latest event, in which reading, and its latest turn, with `over` the latest that
    /// ended.
    pub async fn cursor(&self, id: &str, over: bool) -> Result<Cursor> {
        let seq: Option<i64> = sqlx::query_scalar("SELECT max(last_seq, upto) FROM sessions WHERE id = ?1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        let (reading, turn) = (self.reading(id).await?, self.last_turn(id, over).await?);
        Ok(Cursor { seq: seq.unwrap_or(0) as u64, reading, turn, ..Default::default() })
    }

    /// One session as stored.
    pub async fn session(&self, node_id: &str, id: &str) -> Result<Option<Session>> {
        let row = sqlx::query("SELECT * FROM sessions WHERE node_id = ?1 AND id = ?2")
            .bind(node_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        let mut session: Vec<Session> = row.iter().map(session_from).collect();
        self.with_agents(&mut session).await?;
        Ok(session.pop())
    }

    pub async fn add_push_endpoint(&self, client: &str, endpoint: &str, now_ms: i64) -> Result<()> {
        sqlx::query(
            "INSERT INTO push_endpoints (endpoint, client, created_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT (endpoint) DO UPDATE SET client = excluded.client",
        )
        .bind(endpoint)
        .bind(client)
        .bind(now_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn remove_push_endpoint(&self, endpoint: &str) -> Result<()> {
        sqlx::query("DELETE FROM push_endpoints WHERE endpoint = ?1").bind(endpoint).execute(&self.pool).await?;
        Ok(())
    }

    /// Records a usage alert as sent; false if it already was (ADR-0032).
    pub async fn claim_usage_alert(&self, key: &str, node_id: &str, now_ms: i64) -> Result<bool> {
        let done = sqlx::query(
            "INSERT INTO usage_alerts (key, node_id, created_ms) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
        )
        .bind(key)
        .bind(node_id)
        .bind(now_ms)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Forgets where pushes went for whoever `hears_not`, by the name that [`crate::who::Who`] is written with.
    pub(crate) async fn forget_endpoints(&self, hears_not: impl Fn(&str) -> bool) -> Result<()> {
        for (endpoint, client) in self.push_endpoints_by_client().await? {
            if hears_not(&client) {
                self.remove_push_endpoint(&endpoint).await?;
            }
        }
        Ok(())
    }

    /// Every push endpoint with the client that registered it.
    pub async fn push_endpoints_by_client(&self) -> Result<Vec<(String, String)>> {
        Ok(sqlx::query_as("SELECT endpoint, client FROM push_endpoints ORDER BY created_ms")
            .fetch_all(&self.pool)
            .await?)
    }

    /// Session ids stored for a node.
    pub async fn session_ids(&self, node_name: &str) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT sessions.id FROM sessions JOIN nodes ON nodes.id = sessions.node_id WHERE nodes.name = ?1 ORDER BY 1",
        )
        .bind(node_name)
        .fetch_all(&self.pool)
        .await?)
    }
}

fn pending_from_row(r: &SqliteRow) -> PendingRequest {
    PendingRequest {
        id: r.get("id"),
        session_id: r.get("session_id"),
        kind: match RequestKind::from_str_name(r.get("kind")).unwrap_or_default() {
            RequestKind::Permission => PendingKind::Permission,
            RequestKind::Question => PendingKind::Question,
            RequestKind::Unspecified => PendingKind::Unspecified,
        }
        .into(),
        tool_name: r.get("tool"),
        tool_input_json: r.get("input"),
        created_ms: r.get("created_ms"),
    }
}

/// A [`Filter`] as SQL on `sessions s`, bound as JSON to `?1`. A name that holds a `%` or a `_` stays literal.
macro_rules! filter_sql {
    () => {
        "(?1 ->> 'node' IN ('', s.node_id))
       AND (?1 ->> 'session' IN ('', s.id))
       AND (?1 ->> 'by' IN ('', s.launched_by)
            OR (substr(?1 ->> 'by', -1) = ':' AND substr(s.launched_by, 1, length(?1 ->> 'by')) = ?1 ->> 'by'))
       AND (?1 ->> 'cwd' IN ('', s.cwd) OR substr(s.cwd, 1, length(?1 ->> 'cwd') + 1) = (?1 ->> 'cwd') || '/')
       AND (?1 ->> 'ended' IS NULL OR (?1 ->> 'ended') = (s.ended_ms IS NOT NULL))
       AND NOT EXISTS (SELECT 1 FROM json_each(?1, '$.labels') w
                       WHERE json_extract(s.labels, '$.\"' || w.key || '\"') IS NOT w.value)
       AND NOT EXISTS (SELECT 1 FROM json_each(?1, '$.without') w
                       WHERE json_extract(s.labels, '$.\"' || w.value || '\"') IS NOT NULL)
       AND (?1 ->> 'remote' = '' OR s.id IN (SELECT session_id FROM session_places WHERE remote = ?1 ->> 'remote'))
       -- a fork whose node has not answered yet is none
       AND NOT (s.harness = '' AND s.forked_at > 0)"
    };
}

use filter_sql;

/// With [`filter_sql`], for those that live: said again in words that the index of those is chosen by.
macro_rules! live_sql {
    () => {
        " AND ended_ms IS NULL"
    };
}

/// With [`filter_sql`], for a page of them.
macro_rules! page_sql {
    () => {
        " AND harness <> '' AND (ended_ms IS NULL OR lines > 0) AND (started_ms, id) < (?2, ?3)
              ORDER BY started_ms DESC, id DESC LIMIT ?4"
    };
}

use {live_sql, page_sql};

/// What the hub calls a harness's session, deleted or not. The index leaves out those without one, and is used only
/// when that is said.
/// [`Db::may_name`], within a transaction.
pub(crate) async fn may_name(c: &mut sqlx::SqliteConnection, node_id: &str, id: &str) -> Result<bool> {
    if !is_id(id) {
        return Ok(false);
    }
    let of: Option<String> = sqlx::query_scalar(
        "SELECT node_id FROM sessions WHERE id = ?1 UNION ALL SELECT node_id FROM launches WHERE session_id = ?1
         UNION ALL SELECT node_id FROM deleted_sessions WHERE session_id = ?1 LIMIT 1",
    )
    .bind(id)
    .fetch_optional(c)
    .await?;
    Ok(of.is_none_or(|of| of == node_id))
}

/// The harness whose usual account is on its node's own row, as it was the only one.
pub(crate) const CLAUDE: &str = "claude-code";

const KNOWN_AS: &str = "SELECT id FROM sessions WHERE node_id = ?1 AND harness = ?2 AND harness_session = ?3
       AND harness_session <> ''
     UNION ALL SELECT session_id FROM deleted_sessions WHERE node_id = ?1 AND harness_session = ?3 LIMIT 1";

/// Which sessions a list, the history, a search, a watch or the statistics keep: those that match everything
/// set here. The default keeps all.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Filter {
    /// By its id.
    pub node: String,
    /// Exactly, or ending in `:` every launcher of that kind.
    pub launched_by: String,
    /// Every one of these.
    pub labels: std::collections::HashMap<String, String>,
    /// And none of these, by key.
    pub without: Vec<String>,
    /// This directory and all under it.
    pub cwd: String,
    pub session: String,
    /// Whose, which the record has not: `Hub::wants` goes by it, and nothing here.
    pub person: String,
    /// The repository, by its whole name. [`Self::matches`] has none to go by.
    pub remote: String,
    /// Ended ones alone, or alone those that live.
    pub ended: Option<bool>,
}

impl Filter {
    fn json(&self) -> String {
        serde_json::json!({
            "node": self.node, "session": self.session, "by": self.launched_by, "cwd": self.cwd.trim_end_matches('/'),
            "ended": self.ended, "labels": self.labels, "without": self.without,
            "remote": self.remote,
        })
        .to_string()
    }

    pub fn matches(&self, s: &Session) -> bool {
        let by = &self.launched_by;
        let launcher = by.is_empty()
            || if by.ends_with(':') { s.launched_by.starts_with(by.as_str()) } else { s.launched_by == *by };
        launcher
            && (self.node.is_empty() || self.node == s.node_id)
            && (self.session.is_empty() || self.session == s.id)
            && (self.cwd.is_empty() || crate::labels::under(&s.cwd, &self.cwd))
            && self.ended.is_none_or(|ended| ended == s.ended_ms.is_some())
            && self.labels.iter().all(|(k, v)| s.labels.get(k) == Some(v))
            && !self.without.iter().any(|k| s.labels.contains_key(k))
    }
}

pub(crate) fn session_from(r: &sqlx::sqlite::SqliteRow) -> Session {
    Session {
        id: r.get("id"),
        node_id: r.get("node_id"),
        harness: r.get("harness"),
        cwd: r.get("cwd"),
        transcript_path: r.get("transcript_path"),
        launch: Launch::from_str_name(r.get("launch")).unwrap_or_default().into(),
        pid: r.get::<i64, _>("pid") as u32,
        account_label: r.get("account_label"),
        started_ms: r.get("started_ms"),
        ended_ms: r.get("ended_ms"),
        status: SessionStatus::from_str_name(r.get("status")).unwrap_or_default().into(),
        profile: r.get("profile"),
        account: r.get("account"),
        title: r.get("title"),
        title_source: r.get("title_source"),
        git_branch: r.get("git_branch"),
        last_reply: r.get("last_reply"),
        parent_id: r.get("parent_id"),
        launched_by: r.get("launched_by"),
        labels: serde_json::from_str(r.get("labels")).unwrap_or_default(),
        permission_mode: r.get("permission_mode"),
        prompt_suggestion: r.get("prompt_suggestion"),
        background_tasks: decode_tasks(r.get("background_tasks")),
        // As one before 0.32 may have taken it.
        harness_session: Some(r.get::<String, _>("harness_session")).filter(|id| is_id(id)).unwrap_or_default(),
        caps: Some(r.get::<&[u8], _>("caps")).filter(|c| !c.is_empty()).and_then(|c| Caps::decode(c).ok()),
        from_records: false,
        agents: Vec::new(),
        at_dialog: r.get("at_dialog"),
    }
}

/// What a session was started with beside its person's settings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Held {
    pub bounds: Bounds,
    /// The names of the variables and servers it was lent, which may have been secrets and are not kept.
    pub lent: Vec<String>,
}

/// A session with what its row says beside what its node does.
#[derive(Debug, Clone, Default)]
pub struct Known {
    pub session: Session,
    pub first_prompt: String,
    /// As an answer or a switch last said.
    pub model: String,
    pub effort: String,
    pub last_turn: Option<LastTurn>,
    pub held: Held,
    pub spent: Vec<Spent>,
    /// Who set each of its labels.
    pub(crate) sources: crate::labels::Layers,
    /// The repository that it began in, by its name; empty for none that is known.
    pub remote: String,
    /// What it does not follow of its folder.
    pub unfollowed: Option<Unfollowed>,
    /// That its model does not answer, of the turn at work.
    pub unanswered: Option<Unanswered>,
    /// The session that started it, where one did and is there still.
    pub starter: Option<Box<Session>>,
}

/// What came of a node's word on how a session was begun there: it is taken before the session is there or after, or not, as the
/// hub has that already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Told {
    Before,
    After,
    Not,
}

/// Who waits for a person on a session: its agent, which goes on after it, or apps alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asker {
    Agent,
    App,
}

/// A request that a node holds or held.
pub struct Asked {
    pub node: String,
    pub session: String,
    /// What it asks, in its harness's words.
    pub input: String,
    /// How it was closed, once it was.
    pub closed: Option<RequestClosed>,
}

fn known_from(r: &SqliteRow) -> Known {
    let state = v2::State::decode(r.get::<&[u8], _>("state")).unwrap_or_default();
    Known {
        session: session_from(r),
        first_prompt: r.get("first_prompt"),
        model: r.get("model"),
        effort: r.get("effort"),
        last_turn: Some(r.get::<&[u8], _>("last_turn"))
            .filter(|t| !t.is_empty())
            .and_then(|t| LastTurn::decode(t).ok()),
        held: Held {
            bounds: Bounds::decode(r.get::<&[u8], _>("bounds")).unwrap_or_default(),
            lent: serde_json::from_str(r.get("lent")).unwrap_or_default(),
        },
        spent: spent(r.get("usage")),
        unfollowed: state.unfollowed,
        unanswered: state.unanswered,
        starter: None,
        sources: Default::default(),
        remote: String::new(),
    }
}

/// What a session's row says its messages cost, by model and by whether their prompts were long.
fn spent(usage: &str) -> Vec<Spent> {
    let models: Vec<serde_json::Value> = serde_json::from_str(usage).unwrap_or_default();
    let one = |of: serde_json::Value| {
        let n = |k: &str| of[k].as_u64().unwrap_or(0);
        Spent {
            model: of["model"].as_str().unwrap_or_default().into(),
            long: n("long") != 0,
            messages: n("messages"),
            input: n("input_tokens"),
            output: n("output_tokens"),
            cache_read: n("cache_read_input_tokens"),
            cache_write: n("cache_creation_input_tokens"),
            cache_write_1h: n("ephemeral_1h_input_tokens"),
        }
    };
    models.into_iter().map(one).collect()
}

/// A session's background shells as the column keeps them: length-delimited, one after another.
fn encode_tasks(tasks: &[saarthi_proto::event::v1::BackgroundTask]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for t in tasks {
        saarthi_proto::prost::Message::encode_length_delimited(t, &mut bytes).expect("a Vec grows");
    }
    bytes
}

fn decode_tasks(mut bytes: &[u8]) -> Vec<saarthi_proto::event::v1::BackgroundTask> {
    let mut tasks = Vec::new();
    while !bytes.is_empty() {
        match saarthi_proto::prost::Message::decode_length_delimited(&mut bytes) {
            Ok(t) => tasks.push(t),
            Err(_) => break,
        }
    }
    tasks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::testing::put;
    use saarthi_proto::event::v2::{Fact, fact::Body};
    use serde_json::json;
    use std::collections::HashMap;

    #[tokio::test]
    async fn a_node_keeps_the_tailnet_it_last_linked_over_until_it_links_over_tcp() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.4.0", 1).await.unwrap();
        let row = db.node(&node).await.unwrap().unwrap();
        assert_eq!((row.tailnet.as_str(), row.tailnet_peer.as_str()), ("", ""));
        db.set_node_tailnet(&node, "home", "mac (me@github)").await.unwrap();
        db.register_node("mac", "0.4.0", 2).await.unwrap();
        let row = db.nodes().await.unwrap().remove(0);
        assert_eq!((row.tailnet.as_str(), row.tailnet_peer.as_str()), ("home", "mac (me@github)"));
        db.set_node_tailnet(&node, "", "").await.unwrap();
        assert_eq!(db.node(&node).await.unwrap().unwrap().tailnet, "");
    }

    #[tokio::test]
    async fn a_session_counts_as_just_ended_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let live = Session { id: "s1".into(), harness: "h".into(), cwd: "/w".into(), ..Default::default() };
        assert!(!db.store_session(&node, &live).await.unwrap(), "a live session");
        let ended = Session { ended_ms: Some(9), ..live.clone() };
        assert!(db.store_session(&node, &ended).await.unwrap(), "the first update that ends it");
        assert!(!db.store_session(&node, &ended).await.unwrap(), "not again");
        let unknown = Session { id: "s2".into(), ended_ms: Some(9), ..Default::default() };
        assert!(!db.store_session(&node, &unknown).await.unwrap(), "never seen live");
    }

    #[tokio::test]
    async fn a_sessions_accounts_are_kept_from_its_start_through_each_switch() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let s = Session {
            id: "s1".into(),
            harness: "h".into(),
            cwd: "/w".into(),
            started_ms: 100,
            account: "work".into(),
            ..Default::default()
        };
        // The hub names the token as it spawns, before the node reports the session.
        db.set_session_account(&node, "s1", "work").await.unwrap();
        db.store_session(&node, &s).await.unwrap();
        db.store_session(&node, &s).await.unwrap();
        db.set_session_account(&node, "s1", "personal").await.unwrap();
        // A report that still names it, and a switch back.
        db.store_session(&node, &Session { account: "personal".into(), ..s.clone() }).await.unwrap();
        db.set_session_account(&node, "s1", "work").await.unwrap();
        // Resumed under the machine's own login, a span of its own.
        db.set_session_account(&node, "s1", "").await.unwrap();
        let names: Vec<String> = db.session_accounts(&node, "s1").await.unwrap().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["work", "personal", "work", ""]);
        // Reported first by the node (started at its terminal): from the session's start.
        db.store_session(&node, &Session { id: "s2".into(), ..s.clone() }).await.unwrap();
        assert_eq!(db.session_accounts(&node, "s2").await.unwrap(), [("work".to_string(), 100)]);
        // The machine's own login has none.
        db.store_session(&node, &Session { id: "s3".into(), account: String::new(), ..s }).await.unwrap();
        assert!(db.session_accounts(&node, "s3").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_hub_alone_says_who_launched_a_session() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let by = |id: &'static str| {
            let db = db.clone();
            let node = node.clone();
            async move { db.session(&node, id).await.unwrap().unwrap().launched_by }
        };
        let s = |id: &str| Session { id: id.into(), harness: "h".into(), cwd: "/w".into(), ..Default::default() };
        // Started at the node: the node's, whatever the node reports.
        db.store_session(&node, &Session { launched_by: "client:me".into(), ..s("own") }).await.unwrap();
        assert_eq!(by("own").await, "node:mac");
        // Spawned by a client: recorded before the node reports it, kept through every report.
        db.record_launch(
            &node,
            "spawned",
            "client:phone",
            &Default::default(),
            &Default::default(),
            &Default::default(),
        )
        .await
        .unwrap();
        db.store_session(&node, &s("spawned")).await.unwrap();
        db.store_session(&node, &Session { ended_ms: Some(5), ..s("spawned") }).await.unwrap();
        assert_eq!(by("spawned").await, "client:phone");
        // A fork named after the node's reply takes its resumer, even reported first.
        db.store_session(&node, &s("fork")).await.unwrap();
        db.record_launch(&node, "fork", "client:ctl", &Default::default(), &Default::default(), &Default::default())
            .await
            .unwrap();
        assert_eq!(by("fork").await, "client:ctl");
        // A client's session is never handed to another by a later record.
        db.record_launch(
            &node,
            "spawned",
            "client:other",
            &Default::default(),
            &Default::default(),
            &Default::default(),
        )
        .await
        .unwrap();
        assert_eq!(by("spawned").await, "client:phone");
    }

    #[tokio::test]
    async fn labels_come_with_the_launch_and_a_list_matches_them() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let map =
            |kv: &[(&str, &str)]| kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>();
        let s = |id: &str| Session { id: id.into(), harness: "h".into(), cwd: "/w".into(), ..Default::default() };
        db.record_launch(
            &node,
            "a",
            "client:app",
            &map(&[("job", "1234"), ("app/run.id", "7")]),
            &Default::default(),
            &Default::default(),
        )
        .await
        .unwrap();
        db.store_session(&node, &s("a")).await.unwrap();
        db.record_launch(&node, "b", "client:app", &map(&[("job", "99")]), &Default::default(), &Default::default())
            .await
            .unwrap();
        db.store_session(&node, &s("b")).await.unwrap();
        db.store_session(&node, &s("c")).await.unwrap();
        let ids = |l: HashMap<String, String>| {
            let db = db.clone();
            let f = Filter { labels: l, ..Default::default() };
            async move { db.sessions(&f).await.unwrap().into_iter().map(|s| s.id).collect::<Vec<_>>() }
        };
        assert_eq!(db.session(&node, "a").await.unwrap().unwrap().labels, map(&[("job", "1234"), ("app/run.id", "7")]));
        assert_eq!(db.session(&node, "c").await.unwrap().unwrap().labels, map(&[]));
        assert_eq!(ids(map(&[])).await, ["a", "b", "c"]);
        assert_eq!(ids(map(&[("job", "1234")])).await, ["a"]);
        assert_eq!(ids(map(&[("job", "1234"), ("app/run.id", "7")])).await, ["a"]);
        assert_eq!(ids(map(&[("job", "1234"), ("app/run.id", "8")])).await, Vec::<String>::new());
        assert_eq!(ids(map(&[("nope", "")])).await, Vec::<String>::new());
    }

    /// What is asked for each session a node tells of, each time a client looks or an old one is looked for, reads by an
    /// index and not the whole of what was ever there.
    #[tokio::test]
    async fn what_is_asked_often_reads_no_whole_table() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let live = concat!("SELECT * FROM sessions s WHERE ", filter_sql!(), live_sql!(), " ORDER BY started_ms");
        let page = concat!("SELECT * FROM sessions s WHERE ", filter_sql!(), page_sql!());
        for (sql, index) in [
            (KNOWN_AS, "sessions_by_harness"),
            (live, "sessions_live"),
            (page, "sessions_by_start"),
            (crate::keep::OLD_HEALTH, "health_by_node"),
        ] {
            let plan: Vec<(i64, i64, i64, String)> =
                sqlx::query_as(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
                    .bind("{}")
                    .bind(1)
                    .bind("")
                    .bind(1)
                    .fetch_all(&db.pool)
                    .await
                    .unwrap();
            assert!(plan.iter().any(|p| p.3.contains(index)), "{index}: {plan:?}");
        }
    }

    /// It has every conversation in it.
    #[tokio::test]
    async fn a_new_record_is_its_users_alone() {
        let dir = tempfile::tempdir().unwrap();
        let _db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        for file in std::fs::read_dir(dir.path()).unwrap().flatten() {
            let mode = std::os::unix::fs::PermissionsExt::mode(&file.metadata().unwrap().permissions());
            assert_eq!(mode & 0o777, 0o600, "{:?}", file.path());
        }
    }

    #[tokio::test]
    async fn a_session_keeps_its_claude_token_when_reported_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let s = Session {
            id: "s1".into(),
            harness: "h".into(),
            cwd: "/w".into(),
            account: "work".into(),
            ..Default::default()
        };
        db.store_session(&node, &s).await.unwrap();
        let without = Session { account: String::new(), ..s.clone() };
        db.store_session(&node, &without).await.unwrap();
        assert_eq!(db.session(&node, "s1").await.unwrap().unwrap().account, "work");
        let other = Session { account: "personal".into(), ..s };
        db.store_session(&node, &other).await.unwrap();
        assert_eq!(db.session(&node, "s1").await.unwrap().unwrap().account, "personal");
    }

    #[tokio::test]
    async fn history_leaves_out_a_session_that_kept_no_transcript() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        for (id, started_ms) in [("talked", 1), ("throwaway", 2)] {
            let s = Session {
                id: id.into(),
                harness: "claude-code".into(),
                cwd: format!("/tmp/{id}"),
                started_ms,
                ended_ms: Some(9),
                ..Default::default()
            };
            db.store_session(&node, &s).await.unwrap();
            // Both have an event; only one has a line.
            db.said(&node, id, 1, vec![Fact { body: Some(Body::Turn(Default::default())) }]).await.unwrap();
        }
        let long = "y".repeat(500);
        for (id, line) in [
            ("1", json!({"isMeta": true, "message": {"content": "a skill's body"}})),
            ("2", json!({"message": {"content": [{"type": "tool_result", "content": "x"}]}})),
            ("3", json!({"message": {"content": long}})),
            ("4", json!({"message": {"content": "fix the tests"}})),
        ] {
            let mut line = line;
            line["type"] = "user".into();
            put(&db, &node, "talked", id, line).await;
        }
        let found = db.history(i64::MAX, 50, &Filter::default()).await.unwrap();
        assert_eq!(found.iter().map(|(s, ..)| s.id.as_str()).collect::<Vec<_>>(), ["talked"]);
        assert_eq!(found[0].1, "y".repeat(300), "the opening of what was asked first");
    }

    #[tokio::test]
    async fn a_usage_alert_is_claimed_once_across_nodes() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        assert!(db.claim_usage_alert("seven_day:29889300:pace", "n1", 1).await.unwrap());
        assert!(!db.claim_usage_alert("seven_day:29889300:pace", "n2", 2).await.unwrap());
        assert!(db.claim_usage_alert("seven_day:29889300:near80", "n1", 3).await.unwrap());
    }
}
