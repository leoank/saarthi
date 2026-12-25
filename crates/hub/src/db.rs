//! The hub's record: SQLite in WAL mode through sqlx, schema in `migrations/`. Queries are
//! checked at run time, so building needs no database.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use saarthi_proto::control::v1::ClaudeToken;
use saarthi_proto::event::v1::{HealthSample, Launch, Metric, PendingKind, PendingRequest, Session, SessionStatus};
use saarthi_proto::event::v2::{Caps, RequestKind, Spent};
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
    /// The Claude token its spawned sessions run under when none is picked; empty for its
    /// own login.
    pub default_claude_token: String,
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
}

/// How old an event is, at least, that tells of a time in which the hub did not hear its node.
pub(crate) const LATE_MS: i64 = 60_000;

impl Db {
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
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
        sqlx::migrate!("./migrations").run(&pool).await.context("migrating")?;
        let deleted: Vec<(String, String)> =
            sqlx::query_as("SELECT node_id, session_id FROM deleted_sessions").fetch_all(&pool).await?;
        let deleted = std::sync::Arc::new(std::sync::RwLock::new(deleted.into_iter().collect()));
        Ok(Self { pool, deleted, hearing: Default::default() })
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

    /// Which of the hub's Claude tokens served the API answer `request_id` (item 22).
    pub async fn record_answer_account(
        &self,
        request_id: &str,
        node_id: &str,
        claude_token: &str,
        time_ms: i64,
    ) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO answer_accounts (request_id, node_id, claude_token, time_ms) VALUES (?1, ?2, ?3, ?4)")
            .bind(request_id)
            .bind(node_id)
            .bind(claude_token)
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

    /// The one id of a session its node calls `s.id`: the one the hub has for the harness's session,
    /// deleted or not, when the node lost its state; else what the node says, unless another
    /// session has it, as where a state directory was copied to a second machine.
    pub async fn session_id(&self, node_id: &str, s: &Session) -> Result<String> {
        if s.harness_session.is_empty() {
            return Ok(s.id.clone());
        }
        let known: Option<String> = sqlx::query_scalar(
            "SELECT id FROM sessions WHERE node_id = ?1 AND harness = ?2 AND harness_session = ?3
             UNION ALL SELECT session_id FROM deleted_sessions WHERE node_id = ?1 AND harness_session = ?3 LIMIT 1",
        )
        .bind(node_id)
        .bind(&s.harness)
        .bind(&s.harness_session)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(id) = known {
            return Ok(id);
        }
        let taken: bool = sqlx::query_scalar(
            // The row of one the hub has only written down, or had events of, waits for this.
            "SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1 AND NOT (node_id = ?2 AND harness = ''))
             OR EXISTS (SELECT 1 FROM deleted_sessions WHERE session_id = ?1)",
        )
        .bind(&s.id)
        .bind(node_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(if taken || s.id.is_empty() { new_session_id() } else { s.id.clone() })
    }

    /// Stores a session; true when this update ends a session the hub had as live, which
    /// is when a person is told it ended (ADR-0029).
    pub async fn store_session(&self, node_id: &str, s: &Session) -> Result<bool> {
        if self.is_deleted(node_id, &s.id) {
            return Ok(false);
        }
        // One with no harness is there only for the events that came before it.
        let known: Option<(Option<i64>, String)> =
            sqlx::query_as("SELECT ended_ms, cwd FROM sessions WHERE node_id = ?1 AND id = ?2 AND harness <> ''")
                .bind(node_id)
                .bind(&s.id)
                .fetch_optional(&self.pool)
                .await?;
        // One told of from its transcript alone, of which this hub knows more.
        if known.is_some() && s.from_records {
            return Ok(false);
        }
        let just_ended = s.ended_ms.is_some() && matches!(known, Some((None, _)));
        sqlx::query(
            "INSERT INTO sessions (node_id, id, harness, cwd, transcript_path, launch, pid, account_label, status,
                                   started_ms, ended_ms, profile, claude_token, launched_by, labels, permission_mode, prompt_suggestion, background_tasks, harness_session, caps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                     COALESCE((SELECT launched_by FROM launches WHERE node_id = ?1 AND session_id = ?2),
                              'node:' || COALESCE((SELECT name FROM nodes WHERE id = ?1), '')),
                     COALESCE((SELECT labels FROM launches WHERE node_id = ?1 AND session_id = ?2), '{}'), ?14, ?15, ?16, ?17, ?18)
             ON CONFLICT (id) DO UPDATE SET
               harness = excluded.harness, harness_session = excluded.harness_session, cwd = excluded.cwd, transcript_path = excluded.transcript_path,
               launch = excluded.launch, pid = excluded.pid, account_label = excluded.account_label,
               status = excluded.status, started_ms = excluded.started_ms, ended_ms = excluded.ended_ms,
               profile = excluded.profile,
               claude_token = CASE WHEN excluded.claude_token <> '' THEN excluded.claude_token
                                   ELSE claude_token END,
               permission_mode = CASE WHEN excluded.permission_mode <> '' THEN excluded.permission_mode
                                      ELSE permission_mode END,
               prompt_suggestion = excluded.prompt_suggestion,
               launched_by = CASE WHEN launched_by = '' THEN excluded.launched_by ELSE launched_by END,
               labels = CASE WHEN launched_by = '' THEN excluded.labels ELSE labels END,
               background_tasks = excluded.background_tasks,
               work = iif(excluded.ended_ms IS NULL, work, ''), waits = waits AND excluded.ended_ms IS NULL,
               caps = CASE WHEN length(excluded.caps) > 0 THEN excluded.caps ELSE caps END",
            // claude_token is set by `set_session_claude_token` when the hub starts or resumes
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
        .bind(&s.claude_token)
        .bind(&s.permission_mode)
        .bind(&s.prompt_suggestion)
        .bind(encode_tasks(&s.background_tasks))
        .bind(&s.harness_session)
        .bind(s.caps.as_ref().map(|c| c.encode_to_vec()).unwrap_or_default())
        .execute(&self.pool)
        .await?;
        // A token the node reports (started at its terminal, or switched there): from the
        // session's start when it is the first the hub knows, else from now.
        let first = known.is_none();
        if known.is_none_or(|(_, cwd)| cwd != s.cwd) {
            self.index_title(&s.id).await?;
        }
        let at = if first { s.started_ms } else { crate::node_service::now_ms() };
        self.note_account(node_id, &s.id, &s.claude_token, at).await?;
        // Labelled by the rules for its directory (ADR-0088), once, when first stored.
        if first {
            sqlx::query("DELETE FROM launches WHERE node_id = ?1 AND session_id = ?2")
                .bind(node_id)
                .bind(&s.id)
                .execute(&self.pool)
                .await?;
            self.label_by_rules(node_id, &s.id, &s.cwd).await?;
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
        let open: Vec<(String, String)> =
            sqlx::query_as("SELECT id, session_id FROM requests WHERE node_id = ?1 AND closed_ms IS NULL")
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

    /// Every open request, oldest first, with its node id.
    pub async fn open_pendings(&self) -> Result<Vec<(String, PendingRequest)>> {
        let rows = sqlx::query(
            "SELECT node_id, id, session_id, kind, tool, input, created_ms FROM requests
             WHERE closed_ms IS NULL ORDER BY created_ms",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(|r| (r.get("node_id"), pending_from_row(r))).collect())
    }

    /// Every node's record.
    pub async fn nodes(&self) -> Result<Vec<NodeRow>> {
        Ok(sqlx::query_as(
            "SELECT id, name, version, last_seen_ms, default_claude_token, tailnet, tailnet_peer, app
             FROM nodes ORDER BY name",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// One node's record.
    pub async fn node(&self, node_id: &str) -> Result<Option<NodeRow>> {
        Ok(sqlx::query_as(
            "SELECT id, name, version, last_seen_ms, default_claude_token, tailnet, tailnet_peer, app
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

    /// The Claude token a node's spawned sessions run under when none is picked; empty for
    /// its own login.
    /// The id of the node registered under `name`, if it ever registered.
    pub async fn node_id(&self, name: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT id FROM nodes WHERE name = ?1").bind(name).fetch_optional(&self.pool).await?)
    }

    pub async fn default_claude_token(&self, node_id: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT default_claude_token FROM nodes WHERE id = ?1")
            .bind(node_id)
            .fetch_optional(&self.pool)
            .await?)
    }

    /// Sets a node's default Claude token; false when there is no such node.
    pub async fn set_default_claude_token(&self, node_id: &str, name: &str) -> Result<bool> {
        let done = sqlx::query("UPDATE nodes SET default_claude_token = ?2 WHERE id = ?1")
            .bind(node_id)
            .bind(name)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Records who launched session `id` on the node (ADR-0082), and its labels, before the
    /// node is asked to start it; a session the node reported already, as its own, takes
    /// them too.
    pub async fn record_launch(
        &self,
        node_id: &str,
        id: &str,
        launched_by: &str,
        labels: &std::collections::HashMap<String, String>,
    ) -> Result<()> {
        let labels = serde_json::to_string(labels)?;
        sqlx::query(
            "INSERT OR REPLACE INTO launches (node_id, session_id, launched_by, labels) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(node_id)
        .bind(id)
        .bind(launched_by)
        .bind(&labels)
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "UPDATE sessions SET launched_by = ?3, labels = ?4
             WHERE node_id = ?1 AND id = ?2 AND launched_by LIKE 'node:%'",
        )
        .bind(node_id)
        .bind(id)
        .bind(launched_by)
        .bind(&labels)
        .execute(&self.pool)
        .await?;
        Ok(())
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
    pub async fn set_session_claude_token(&self, node_id: &str, id: &str, name: &str) -> Result<()> {
        sqlx::query("UPDATE sessions SET claude_token = ?3 WHERE node_id = ?1 AND id = ?2")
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
            "SELECT claude_token FROM session_accounts WHERE node_id = ?1 AND session_id = ?2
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
        sqlx::query(
            "INSERT INTO session_accounts (node_id, session_id, claude_token, from_ms) VALUES (?1, ?2, ?3, ?4)",
        )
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
            "SELECT claude_token, from_ms FROM session_accounts WHERE node_id = ?1 AND session_id = ?2
             ORDER BY from_ms, rowid",
        )
        .bind(node_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Brings the token record up to the file the hub read at start: a new name is first
    /// seen now; a known name whose fingerprint changed is a renewed token, first seen now
    /// with its hand-set expiry, reminder and usage cleared. Names no longer in the file
    /// keep their rows.
    pub async fn sync_claude_tokens(&self, fingerprints: &[(String, String)], now_ms: i64) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for (name, fp) in fingerprints {
            sqlx::query(
                "INSERT INTO claude_tokens (name, fingerprint, first_seen_ms) VALUES (?1, ?2, ?3)
                 ON CONFLICT (name) DO UPDATE SET
                   fingerprint = excluded.fingerprint, first_seen_ms = excluded.first_seen_ms,
                   expires_ms = NULL, reminded_ms = NULL, usage_ms = NULL,
                   five_hour_pct = NULL, five_hour_resets_s = NULL,
                   seven_day_pct = NULL, seven_day_resets_s = NULL
                 WHERE claude_tokens.fingerprint <> excluded.fingerprint",
            )
            .bind(name)
            .bind(fp)
            .bind(now_ms)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// The named tokens' records, in the order given (the names the hub holds now).
    pub async fn claude_tokens(&self, names: &[&str]) -> Result<Vec<ClaudeToken>> {
        let mut out = Vec::new();
        for name in names {
            let Some(r) = sqlx::query("SELECT * FROM claude_tokens WHERE name = ?1")
                .bind(name)
                .fetch_optional(&self.pool)
                .await?
            else {
                continue;
            };
            let first_seen_ms: i64 = r.get("first_seen_ms");
            let set: Option<i64> = r.get("expires_ms");
            out.push(ClaudeToken {
                name: r.get("name"),
                first_seen_ms,
                expires_ms: set.unwrap_or(first_seen_ms + crate::claude_tokens::LIFETIME_MS),
                expiry_set: set.is_some(),
                usage_ms: r.get::<Option<i64>, _>("usage_ms").unwrap_or(0),
                five_hour_pct: r.get("five_hour_pct"),
                five_hour_resets_s: r.get("five_hour_resets_s"),
                seven_day_pct: r.get("seven_day_pct"),
                seven_day_resets_s: r.get("seven_day_resets_s"),
                default_model: r.get("default_model"),
            });
        }
        Ok(out)
    }

    /// Sets a token's default model (ADR-0079), empty to clear; false when the hub has no
    /// such token.
    pub async fn set_claude_token_model(&self, name: &str, model: &str) -> Result<bool> {
        let done = sqlx::query("UPDATE claude_tokens SET default_model = ?2 WHERE name = ?1")
            .bind(name)
            .bind(model)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// A token's default model; empty when it has none or the hub has no record of it.
    pub async fn claude_token_model(&self, name: &str) -> Result<String> {
        let model: Option<String> = sqlx::query_scalar("SELECT default_model FROM claude_tokens WHERE name = ?1")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(model.unwrap_or_default())
    }

    /// Sets (or with None clears) a token's expiry by hand, and lets its reminder go out
    /// again for the new date; false when the hub has no such token.
    pub async fn set_claude_token_expiry(&self, name: &str, expires_ms: Option<i64>) -> Result<bool> {
        let done = sqlx::query("UPDATE claude_tokens SET expires_ms = ?2, reminded_ms = NULL WHERE name = ?1")
            .bind(name)
            .bind(expires_ms)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Claims the expiry reminder of a token due one by `now_ms`: true once, when it is
    /// within `REMIND_MS` of expiring and has not been reminded for this date.
    pub async fn claim_expiry_reminder(&self, name: &str, now_ms: i64) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE claude_tokens SET reminded_ms = ?2
             WHERE name = ?1 AND reminded_ms IS NULL
               AND coalesce(expires_ms, first_seen_ms + ?3) - ?4 <= ?2",
        )
        .bind(name)
        .bind(now_ms)
        .bind(crate::claude_tokens::LIFETIME_MS)
        .bind(crate::claude_tokens::REMIND_MS)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Records the windows a session under a token reported; older reports than the one
    /// stored are ignored.
    pub async fn record_claude_token_usage(&self, name: &str, w: &Windows) -> Result<()> {
        sqlx::query(
            "UPDATE claude_tokens SET usage_ms = ?2, five_hour_pct = ?3, five_hour_resets_s = ?4,
               seven_day_pct = ?5, seven_day_resets_s = ?6
             WHERE name = ?1 AND coalesce(usage_ms, 0) <= ?2",
        )
        .bind(name)
        .bind(w.time_ms)
        .bind(w.five_hour_pct)
        .bind(w.five_hour_resets_s)
        .bind(w.seven_day_pct)
        .bind(w.seven_day_resets_s)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Sessions of one node, or of every node when `node_id` is empty, that `filter` keeps.
    pub async fn sessions(&self, node_id: &str, include_ended: bool, filter: &Filter) -> Result<Vec<Session>> {
        let rows = sqlx::query(concat!(
            "SELECT * FROM sessions s WHERE (?1 = '' OR node_id = ?1) AND (?2 OR ended_ms IS NULL)
               -- a fork whose node has not answered yet is none
               AND NOT (harness = '' AND forked_at > 0) AND ",
            filter_sql!("3", "4"),
            " ORDER BY started_ms",
        ))
        .bind(node_id)
        .bind(include_ended)
        .bind(&filter.launched_by)
        .bind(serde_json::to_string(&filter.labels)?)
        .fetch_all(&self.pool)
        .await?;
        let mut sessions: Vec<Session> = rows.iter().map(session_from).collect();
        self.with_agents(&mut sessions).await?;
        Ok(sessions)
    }

    /// Sessions started before `before_ms`, newest first, at most `limit`, each with its first prompt and
    /// its token totals by model: only those that ever had a line, since one without (a tool's throwaway
    /// run that kept none) has no conversation to show or resume.
    pub async fn history(
        &self,
        node_id: &str,
        before_ms: i64,
        limit: i64,
        filter: &Filter,
    ) -> Result<Vec<(Session, String, Vec<Spent>)>> {
        let rows = sqlx::query(concat!(
            "SELECT * FROM sessions s WHERE (?1 = '' OR node_id = ?1) AND started_ms < ?2 AND lines > 0
               AND harness <> '' AND ",
            filter_sql!("4", "5"),
            " ORDER BY started_ms DESC LIMIT ?3",
        ))
        .bind(node_id)
        .bind(before_ms)
        .bind(limit)
        .bind(&filter.launched_by)
        .bind(serde_json::to_string(&filter.labels)?)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(|r| (session_from(r), r.get("first_prompt"), spent(r.get("usage")))).collect())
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

/// [`Filter`] as SQL, its launcher bound to `?$by` and its labels, as a JSON object, to
/// `?$labels`. A launcher ending in `:` matches by prefix, compared with `substr` so a name
/// holding `%` or `_` stays literal.
macro_rules! filter_sql {
    ($by:literal, $labels:literal) => {
        concat!(
            "(?",
            $by,
            " = '' OR s.launched_by = ?",
            $by,
            " OR (substr(?",
            $by,
            ", -1) = ':' AND substr(s.launched_by, 1, length(?",
            $by,
            ")) = ?",
            $by,
            "))",
            " AND NOT EXISTS (SELECT 1 FROM json_each(?",
            $labels,
            ") w",
            " WHERE json_extract(s.labels, '$.\"' || w.key || '\"') IS NOT w.value)"
        )
    };
}
use filter_sql;

/// Which sessions a list, the history, a search or a watch keeps (phase PHS-20261126-f3e51h
/// item 6): those `launched_by` names, exactly or, ending in `:`, every launcher of that kind;
/// and those with every one of `labels`. The default keeps all.
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub launched_by: String,
    pub labels: std::collections::HashMap<String, String>,
}

impl Filter {
    pub fn matches(&self, s: &Session) -> bool {
        let by = &self.launched_by;
        let launcher = by.is_empty()
            || if by.ends_with(':') { s.launched_by.starts_with(by.as_str()) } else { s.launched_by == *by };
        launcher && self.labels.iter().all(|(k, v)| s.labels.get(k) == Some(v))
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
        claude_token: r.get("claude_token"),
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
        harness_session: r.get("harness_session"),
        caps: Some(r.get::<&[u8], _>("caps")).filter(|c| !c.is_empty()).and_then(|c| Caps::decode(c).ok()),
        from_records: false,
        agents: Vec::new(),
    }
}

/// What a session's row says its messages cost, by model.
fn spent(usage: &str) -> Vec<Spent> {
    let models: BTreeMap<String, BTreeMap<String, u64>> = serde_json::from_str(usage).unwrap_or_default();
    let one = |(model, n): (String, BTreeMap<String, u64>)| {
        let n = |k: &str| n.get(k).copied().unwrap_or(0);
        Spent {
            model,
            messages: n("messages"),
            input: n("input_tokens"),
            output: n("output_tokens"),
            cache_read: n("cache_read_input_tokens"),
            cache_write: n("cache_creation_input_tokens"),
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

/// An account's rate-limit windows as one `rate_limit_event` reported them (ADR-0042).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Windows {
    pub time_ms: i64,
    pub five_hour_pct: Option<f64>,
    pub five_hour_resets_s: Option<i64>,
    pub seven_day_pct: Option<f64>,
    pub seven_day_resets_s: Option<i64>,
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
            claude_token: "work".into(),
            ..Default::default()
        };
        // The hub names the token as it spawns, before the node reports the session.
        db.set_session_claude_token(&node, "s1", "work").await.unwrap();
        db.store_session(&node, &s).await.unwrap();
        db.store_session(&node, &s).await.unwrap();
        db.set_session_claude_token(&node, "s1", "personal").await.unwrap();
        // A report that still names it, and a switch back.
        db.store_session(&node, &Session { claude_token: "personal".into(), ..s.clone() }).await.unwrap();
        db.set_session_claude_token(&node, "s1", "work").await.unwrap();
        // Resumed under the machine's own login, a span of its own.
        db.set_session_claude_token(&node, "s1", "").await.unwrap();
        let names: Vec<String> = db.session_accounts(&node, "s1").await.unwrap().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["work", "personal", "work", ""]);
        // Reported first by the node (started at its terminal): from the session's start.
        db.store_session(&node, &Session { id: "s2".into(), ..s.clone() }).await.unwrap();
        assert_eq!(db.session_accounts(&node, "s2").await.unwrap(), [("work".to_string(), 100)]);
        // The machine's own login has none.
        db.store_session(&node, &Session { id: "s3".into(), claude_token: String::new(), ..s }).await.unwrap();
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
        db.record_launch(&node, "spawned", "client:phone", &Default::default()).await.unwrap();
        db.store_session(&node, &s("spawned")).await.unwrap();
        db.store_session(&node, &Session { ended_ms: Some(5), ..s("spawned") }).await.unwrap();
        assert_eq!(by("spawned").await, "client:phone");
        // A fork named after the node's reply takes its resumer, even reported first.
        db.store_session(&node, &s("fork")).await.unwrap();
        db.record_launch(&node, "fork", "client:ctl", &Default::default()).await.unwrap();
        assert_eq!(by("fork").await, "client:ctl");
        // A client's session is never handed to another by a later record.
        db.record_launch(&node, "spawned", "client:other", &Default::default()).await.unwrap();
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
        db.record_launch(&node, "a", "client:app", &map(&[("job", "1234"), ("app/run.id", "7")])).await.unwrap();
        db.store_session(&node, &s("a")).await.unwrap();
        db.record_launch(&node, "b", "client:app", &map(&[("job", "99")])).await.unwrap();
        db.store_session(&node, &s("b")).await.unwrap();
        db.store_session(&node, &s("c")).await.unwrap();
        let ids = |l: HashMap<String, String>| {
            let db = db.clone();
            let f = Filter { labels: l, ..Default::default() };
            async move { db.sessions("", true, &f).await.unwrap().into_iter().map(|s| s.id).collect::<Vec<_>>() }
        };
        assert_eq!(db.session(&node, "a").await.unwrap().unwrap().labels, map(&[("job", "1234"), ("app/run.id", "7")]));
        assert_eq!(db.session(&node, "c").await.unwrap().unwrap().labels, map(&[]));
        assert_eq!(ids(map(&[])).await, ["a", "b", "c"]);
        assert_eq!(ids(map(&[("job", "1234")])).await, ["a"]);
        assert_eq!(ids(map(&[("job", "1234"), ("app/run.id", "7")])).await, ["a"]);
        assert_eq!(ids(map(&[("job", "1234"), ("app/run.id", "8")])).await, Vec::<String>::new());
        assert_eq!(ids(map(&[("nope", "")])).await, Vec::<String>::new());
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
            claude_token: "work".into(),
            ..Default::default()
        };
        db.store_session(&node, &s).await.unwrap();
        let without = Session { claude_token: String::new(), ..s.clone() };
        db.store_session(&node, &without).await.unwrap();
        assert_eq!(db.session(&node, "s1").await.unwrap().unwrap().claude_token, "work");
        let other = Session { claude_token: "personal".into(), ..s };
        db.store_session(&node, &other).await.unwrap();
        assert_eq!(db.session(&node, "s1").await.unwrap().unwrap().claude_token, "personal");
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
        let found = db.history("", i64::MAX, 50, &Filter::default()).await.unwrap();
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

    #[tokio::test]
    async fn a_renewed_token_starts_its_year_again_and_reminds_once_per_expiry() {
        use crate::claude_tokens::{LIFETIME_MS, REMIND_MS};
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let fp = |n: &str, f: &str| vec![(n.to_string(), f.to_string())];
        db.sync_claude_tokens(&fp("work", "aaaa"), 1_000).await.unwrap();
        // The same token at the next start: nothing changes.
        db.sync_claude_tokens(&fp("work", "aaaa"), 2_000).await.unwrap();
        let t = &db.claude_tokens(&["work", "gone"]).await.unwrap()[0];
        assert_eq!((t.first_seen_ms, t.expires_ms), (1_000, 1_000 + LIFETIME_MS));

        let due = 1_000 + LIFETIME_MS - REMIND_MS;
        assert!(!db.claim_expiry_reminder("work", due - 1).await.unwrap(), "not yet");
        assert!(db.claim_expiry_reminder("work", due).await.unwrap(), "a month before");
        assert!(!db.claim_expiry_reminder("work", due + 1).await.unwrap(), "once");
        // A new date by hand: reminded again when that one is near.
        assert!(db.set_claude_token_expiry("work", Some(due + REMIND_MS + 10)).await.unwrap());
        assert!(!db.claim_expiry_reminder("work", due).await.unwrap());
        assert!(db.claim_expiry_reminder("work", due + 10).await.unwrap());

        let w = Windows { time_ms: 50, five_hour_pct: Some(4.0), ..Default::default() };
        db.record_claude_token_usage("work", &w).await.unwrap();
        let older = Windows { time_ms: 40, five_hour_pct: Some(99.0), ..Default::default() };
        db.record_claude_token_usage("work", &older).await.unwrap();
        assert_eq!(db.claude_tokens(&["work"]).await.unwrap()[0].five_hour_pct, Some(4.0));

        // Renewed: a new fingerprint under the name starts over, its hand-set date and
        // usage gone.
        db.sync_claude_tokens(&fp("work", "bbbb"), 9_000).await.unwrap();
        let t = &db.claude_tokens(&["work"]).await.unwrap()[0];
        assert_eq!((t.first_seen_ms, t.expires_ms, t.expiry_set, t.usage_ms), (9_000, 9_000 + LIFETIME_MS, false, 0));
        assert!(!db.set_claude_token_expiry("nope", None).await.unwrap());
    }
}
