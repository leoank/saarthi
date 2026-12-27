//! Deleting sessions and dropping old transcripts (ADR-0065). A deleted session's id is
//! remembered, in the database and in memory since every stored event is checked against
//! it, so a node re-sending its lines cannot bring it back. Retention, when set, thins
//! sessions that ended long ago to what their History row and search need.

use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use saarthi_proto::event::v2::Event;
use saarthi_proto::prost::Message;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, Row, SqliteConnection};

use crate::db::Db;

/// What became of a request to delete a session.
#[derive(Debug, PartialEq)]
pub enum Deleted {
    Done,
    /// It is still running: it has to be ended first.
    Live,
    Missing,
}

/// How long health samples are kept: the charts show a day, and divide each sample by the time
/// since the one before, so they are not thinned (ADR-0101).
pub(crate) const HEALTH_DAYS: i64 = 7;
/// How long what is kept only for a while longer than it is needed stays: alerts whose window has
/// long been over, closed requests (their events tell of them), prompts that never arrived.
const PAST_DAYS: i64 = 30;
const DAY_MS: i64 = 86_400_000;

/// Health is a row for each figure of each sample, by node and time.
pub(crate) const OLD_HEALTH: &str = "DELETE FROM health WHERE node_id IN (SELECT id FROM nodes) AND time_ms < ?1";

impl Db {
    pub fn is_deleted(&self, node_id: &str, session_id: &str) -> bool {
        self.deleted.read().is_ok_and(|d| d.contains(&(node_id.to_string(), session_id.to_string())))
    }

    /// Deletes a session that has ended: its row, events, held requests and search entries,
    /// remembering its id.
    pub async fn delete_session(&self, node_id: &str, session_id: &str, now_ms: i64) -> Result<Deleted> {
        let ended: Option<(Option<i64>, String)> =
            sqlx::query_as("SELECT ended_ms, harness_session FROM sessions WHERE node_id = ?1 AND id = ?2")
                .bind(node_id)
                .bind(session_id)
                .fetch_optional(&self.pool)
                .await?;
        let own = match ended {
            None => return Ok(Deleted::Missing),
            Some((None, _)) => return Ok(Deleted::Live),
            Some((Some(_), own)) => own,
        };
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        erase(&mut tx, session_id).await?;
        sqlx::query(
            "INSERT OR REPLACE INTO deleted_sessions (node_id, session_id, deleted_ms, harness_session) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(node_id)
        .bind(session_id)
        .bind(now_ms)
        .bind(own)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if let Ok(mut d) = self.deleted.write() {
            d.insert((node_id.to_string(), session_id.to_string()));
        }
        Ok(Deleted::Done)
    }

    /// Deletes what was deleted in `from`, another database of this hub, by the names its sessions have on their
    /// nodes; how many there are. One that is not here is remembered all the same.
    pub async fn delete_again(&self, from: &Path) -> Result<usize> {
        let options = SqliteConnectOptions::new().filename(from).read_only(true);
        let mut other = SqliteConnection::connect_with(&options).await?;
        let gone: Vec<(String, String, String, i64)> = sqlx::query_as(
            "SELECT n.name, d.session_id, d.harness_session, d.deleted_ms FROM deleted_sessions d
             JOIN nodes n ON n.id = d.node_id WHERE d.harness_session <> ''",
        )
        .fetch_all(&mut other)
        .await?;
        for (node, id, own, at) in &gone {
            let node = match self.node_id(node).await? {
                Some(id) => id,
                None => self.register_node(node, "", *at).await?.0,
            };
            let here: Vec<String> =
                sqlx::query_scalar("SELECT id FROM sessions WHERE node_id = ?1 AND harness_session = ?2")
                    .bind(&node)
                    .bind(own)
                    .fetch_all(&self.pool)
                    .await?;
            for id in &here {
                // Nothing runs while the hub is stopped, whatever its row says.
                let ended = "UPDATE sessions SET ended_ms = coalesce(ended_ms, ?2) WHERE id = ?1";
                sqlx::query(ended).bind(id).bind(at).execute(&self.pool).await?;
                self.delete_session(&node, id, *at).await?;
            }
            if here.is_empty() {
                sqlx::query("INSERT OR IGNORE INTO deleted_sessions (node_id, session_id, deleted_ms, harness_session) VALUES (?1, ?2, ?3, ?4)")
                    .bind(&node)
                    .bind(id)
                    .bind(at)
                    .bind(own)
                    .execute(&self.pool)
                    .await?;
            }
        }
        Ok(gone.len())
    }

    /// Drops the records of sessions that ended before `ended_before_ms` and the facts read from them,
    /// but for the first prompt's; how many events it dropped. What was counted of them stays, on the
    /// session's row and in the statistics, and so do the facts that had no record.
    pub async fn prune(&self, ended_before_ms: i64) -> Result<u64> {
        let sessions: Vec<i64> = sqlx::query_scalar(
            "SELECT n FROM sessions s WHERE ended_ms < ?1
             AND EXISTS (SELECT 1 FROM records r WHERE r.id > s.n << 32 AND r.id < s.n + 1 << 32)",
        )
        .bind(ended_before_ms)
        .fetch_all(&self.pool)
        .await?;
        let mut dropped = 0;
        for n in sessions {
            let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
            give(&mut tx, n).await?;
            let first: Option<i64> = sqlx::query_scalar(
                "SELECT e.id FROM events e JOIN sessions s ON s.n = ?1 JOIN session_prompts p ON p.session_id = s.id
                 JOIN records r ON r.id = e.id AND r.name = p.line_id
                 WHERE e.id > ?1 << 32 AND e.id < ?1 + 1 << 32 ORDER BY e.id LIMIT 1",
            )
            .bind(n)
            .fetch_optional(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE sessions SET thinned_ms = max(thinned_ms, coalesce((SELECT max(e.time_ms) FROM events e
                   JOIN records r ON r.id = e.id WHERE e.id > ?1 << 32 AND e.id < ?1 + 1 << 32), 0)) WHERE n = ?1",
            )
            .bind(n)
            .execute(&mut *tx)
            .await?;
            for table in ["search_text WHERE rowid", "events WHERE id"] {
                let sql = format!(
                    "DELETE FROM {table} IN (SELECT id FROM records WHERE id > ?1 << 32 AND id < ?1 + 1 << 32 AND id <> ?2)"
                );
                let done =
                    sqlx::query(sqlx::AssertSqlSafe(sql)).bind(n).bind(first.unwrap_or(0)).execute(&mut *tx).await?;
                dropped += if table.starts_with("events") { done.rows_affected() } else { 0 };
            }
            for sql in [
                "DELETE FROM records WHERE id > ?1 << 32 AND id < ?1 + 1 << 32",
                "DELETE FROM agents WHERE session = ?1",
            ] {
                sqlx::query(sql).bind(n).execute(&mut *tx).await?;
            }
            tx.commit().await?;
        }
        Ok(dropped)
    }

    /// Drops what nothing asks for any more, whatever is kept of the sessions.
    pub async fn sweep(&self, now_ms: i64) -> Result<()> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        // The account that served an answer goes on the answer's own row.
        sqlx::query(
            "UPDATE usage_messages SET account = a.account FROM answer_accounts a
             WHERE a.request_id = usage_messages.request_id AND a.time_ms < ?1",
        )
        .bind(now_ms - HEALTH_DAYS * DAY_MS)
        .execute(&mut *tx)
        .await?;
        for (sql, days) in [
            ("DELETE FROM answer_accounts WHERE time_ms < ?1", HEALTH_DAYS),
            (OLD_HEALTH, HEALTH_DAYS),
            ("DELETE FROM usage_alerts WHERE created_ms < ?1", PAST_DAYS),
            ("DELETE FROM requests WHERE closed_ms < ?1", PAST_DAYS),
            ("DELETE FROM sent_prompts WHERE time_ms < ?1", PAST_DAYS),
            ("DELETE FROM asked WHERE asked_ms < ?1", 1),
            ("DELETE FROM invites WHERE used_ms IS NULL AND expires_ms < ?1", PAST_DAYS),
            ("DELETE FROM asked_hash WHERE asked_ms < ?1", 1),
        ] {
            sqlx::query(sql).bind(now_ms - days * DAY_MS).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        // A fork whose node never answered, and never told of it since.
        let never: Vec<String> =
            sqlx::query_scalar("SELECT id FROM sessions WHERE harness = '' AND forked_at > 0 AND started_ms < ?1")
                .bind(now_ms - DAY_MS)
                .fetch_all(&self.pool)
                .await?;
        for id in never {
            self.undo_fork(&id).await?;
        }
        Ok(())
    }

    /// Takes back a fork written down before its node was asked, which refused it.
    pub async fn undo_fork(&self, id: &str) -> Result<()> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let unborn: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sessions WHERE id = ?1 AND harness = '' AND forked_at > 0)",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if unborn {
            erase(&mut tx, id).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Records that session `child` was forked from `parent` and reads through it what the parent has
    /// up to the seq `upto` (ADR-0099). Before any event of the child's own.
    pub async fn inherit(&self, child: &str, parent: &str, upto: u64) -> Result<()> {
        let mut c = self.pool.acquire().await?;
        inherit(&mut c, child, parent, upto).await
    }
}

pub(crate) async fn inherit(c: &mut SqliteConnection, child: &str, parent: &str, upto: u64) -> Result<()> {
    sqlx::query(
        "UPDATE sessions SET parent_id = ?2, inherits = p.n, upto = ?3, first_prompt = p.first_prompt, lines = p.lines
         FROM (SELECT n, first_prompt, lines FROM sessions WHERE id = ?2) p WHERE id = ?1",
    )
    .bind(child)
    .bind(parent)
    .bind(upto as i64)
    .execute(c)
    .await?;
    Ok(())
}

/// Drops a session and all that is kept of it, its lines handed on first.
async fn erase(c: &mut SqliteConnection, id: &str) -> Result<()> {
    // What it used of a quota stays used (ADR-0111).
    sqlx::query(
        "INSERT OR REPLACE INTO spenders (session_id, labels, launched_by) SELECT id, labels, launched_by FROM sessions
         WHERE id = ?1 AND id IN (SELECT session_id FROM spent)",
    )
    .bind(id)
    .execute(&mut *c)
    .await?;
    let n: i64 = sqlx::query_scalar("SELECT n FROM sessions WHERE id = ?1").bind(id).fetch_one(&mut *c).await?;
    give(c, n).await?;
    for sql in [
        "DELETE FROM search_text WHERE rowid > ?1 << 32 AND rowid < ?1 + 1 << 32",
        "DELETE FROM search_title WHERE rowid = ?1",
        "DELETE FROM events WHERE id > ?1 << 32 AND id < ?1 + 1 << 32",
        "DELETE FROM records WHERE id > ?1 << 32 AND id < ?1 + 1 << 32",
        "DELETE FROM turns WHERE session = ?1",
        "DELETE FROM given WHERE session = ?1",
        "DELETE FROM agents WHERE session = ?1",
        "DELETE FROM sessions WHERE n = ?1",
    ] {
        sqlx::query(sql).bind(n).execute(&mut *c).await?;
    }
    for sql in [
        "DELETE FROM requests WHERE session_id = ?1",
        "DELETE FROM launches WHERE session_id = ?1",
        "DELETE FROM usage_messages WHERE session_id = ?1",
        "DELETE FROM session_prompts WHERE session_id = ?1",
        "DELETE FROM session_accounts WHERE session_id = ?1",
        "DELETE FROM sent_prompts WHERE session_id = ?1",
        "DELETE FROM drafts WHERE session_id = ?1",
        "DELETE FROM refused WHERE session_id = ?1",
        "DELETE FROM session_places WHERE session_id = ?1",
        // By which quota it counts of what it used is known by them still.
        "DELETE FROM label_sources WHERE session_id = ?1 AND session_id NOT IN (SELECT session_id FROM spenders)",
    ] {
        sqlx::query(sql).bind(id).execute(&mut *c).await?;
    }
    Ok(())
}

/// Before session `n` loses its events, hands those its forks read to the one with the furthest point, at
/// the seqs they have, and its other forks then read them there: no cursor moves, nor the point of a
/// fork of a fork (ADR-0099). Past ingest, which would count them again.
async fn give(c: &mut SqliteConnection, n: i64) -> Result<()> {
    let heir: Option<(i64, i64)> =
        sqlx::query_as("SELECT n, upto FROM sessions WHERE inherits = ?1 ORDER BY upto DESC, n LIMIT 1")
            .bind(n)
            .fetch_optional(&mut *c)
            .await?;
    let Some((heir, upto)) = heir else { return Ok(()) };
    let given = sqlx::query("SELECT id, body FROM events WHERE id > ?1 << 32 AND id <= (?1 << 32 | ?2) ORDER BY id")
        .bind(n)
        .bind(upto)
        .fetch_all(&mut *c)
        .await?;
    // The index keeps no text, so a row of it cannot move: it is made again from the event.
    for r in &given {
        let words = crate::record::words_of(&Event::decode(r.get::<&[u8], _>("body"))?).join("\n");
        if !words.is_empty() {
            let at: i64 = r.get("id");
            sqlx::query("DELETE FROM search_text WHERE rowid = ?1").bind(at).execute(&mut *c).await?;
            sqlx::query("INSERT INTO search_text (rowid, body) VALUES (?1, ?2)")
                .bind(heir << 32 | at & 0xffff_ffff)
                .bind(words)
                .execute(&mut *c)
                .await?;
        }
    }
    for table in ["events", "records"] {
        let sql = format!(
            "UPDATE {table} SET id = ?3 << 32 | (id & 4294967295) WHERE id > ?1 << 32 AND id <= (?1 << 32 | ?2)"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql)).bind(n).bind(upto).bind(heir).execute(&mut *c).await?;
    }
    // Where they were written: what was given to it itself first, as far as that goes.
    for sql in [
        "INSERT OR IGNORE INTO given (session, upto, node_id, harness_session, cwd, transcript_path)
         SELECT ?3, min(upto, ?2), node_id, harness_session, cwd, transcript_path FROM given WHERE session = ?1 ORDER BY upto",
        "INSERT OR IGNORE INTO given (session, upto, node_id, harness_session, cwd, transcript_path)
         SELECT ?3, ?2, node_id, harness_session, cwd, transcript_path FROM sessions WHERE n = ?1",
    ] {
        sqlx::query(sql).bind(n).bind(upto).bind(heir).execute(&mut *c).await?;
    }
    // What they cost stays in the totals of those who read them, and is counted for nobody else.
    sqlx::query(
        "INSERT OR IGNORE INTO usage_messages (node_id, session_id, message_id, seq, copy, time_ms, model, effort,
             agent, input, output, cache_read, cache_write, cache_write_1h, tool_uses, request_id)
         SELECT h.node_id, h.id, u.message_id, u.seq, 1, u.time_ms, u.model, u.effort, u.agent, u.input, u.output,
             u.cache_read, u.cache_write, u.cache_write_1h, u.tool_uses, u.request_id
         FROM sessions p JOIN usage_messages u ON u.session_id = p.id AND u.seq <= ?2 JOIN sessions h ON h.n = ?3
         WHERE p.n = ?1",
    )
    .bind(n)
    .bind(upto)
    .bind(heir)
    .execute(&mut *c)
    .await?;
    sqlx::query(
        // Its own go on after what it was given, though it may have none yet.
        "UPDATE sessions SET last_seq = max(sessions.last_seq, sessions.upto), inherits = p.inherits,
                upto = CASE WHEN p.inherits IS NULL THEN 0 ELSE min(p.upto, sessions.upto) END
         FROM (SELECT inherits, upto FROM sessions WHERE n = ?1) p WHERE n = ?2",
    )
    .bind(n)
    .bind(heir)
    .execute(&mut *c)
    .await?;
    sqlx::query("UPDATE sessions SET inherits = ?2 WHERE inherits = ?1").bind(n).bind(heir).execute(&mut *c).await?;
    Ok(())
}

/// Drops what is past keeping once an hour, and, when `days` says how many are kept, the transcripts of
/// sessions ended longer ago; until the hub stops.
pub async fn run_retention(db: Db, days: Option<u64>) {
    let mut hourly = tokio::time::interval(Duration::from_secs(3600));
    loop {
        hourly.tick().await;
        let now = crate::node_service::now_ms();
        if let Err(e) = db.sweep(now).await {
            tracing::warn!(error = %format!("{e:#}"), "dropping old rows failed");
        }
        let Some(days) = days else { continue };
        match db.prune(now - days as i64 * DAY_MS).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(events = n, days, "dropped old transcripts"),
            Err(e) => tracing::warn!(error = %format!("{e:#}"), "dropping old transcripts failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::testing::put;
    use saarthi_proto::event::v1::{HealthSample, Metric, Session};
    use saarthi_proto::event::v2::{Fact, Turn, fact::Body};
    use serde_json::json;

    async fn db(dir: &std::path::Path) -> (Db, String) {
        let db = Db::open(&dir.join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("n", "0", 1).await.unwrap();
        (db, node)
    }

    fn session(id: &str, ended_ms: Option<i64>) -> Session {
        Session { id: id.into(), harness: "h".into(), cwd: "/w".into(), started_ms: 1, ended_ms, ..Default::default() }
    }

    fn line(kind: &str, text: &str) -> serde_json::Value {
        json!({"type": kind, "message": {"id": text, "model": "m", "usage": {"output_tokens": 5},
            "content": [{"type": "text", "text": text}]}})
    }

    #[tokio::test]
    async fn a_deleted_session_stays_deleted_and_old_ones_are_thinned() {
        let dir = tempfile::tempdir().unwrap();
        let (hub, node) = db(dir.path()).await;
        hub.store_session(&node, &session("gone", Some(10))).await.unwrap();
        hub.store_session(&node, &session("live", None)).await.unwrap();
        put(&hub, &node, "gone", "1", line("user", "hello")).await;

        assert_eq!(hub.delete_session(&node, "live", 20).await.unwrap(), Deleted::Live);
        assert_eq!(hub.delete_session(&node, "nothing", 20).await.unwrap(), Deleted::Missing);
        assert_eq!(hub.delete_session(&node, "gone", 20).await.unwrap(), Deleted::Done);
        assert!(hub.session(&node, "gone").await.unwrap().is_none());
        assert!(hub.session_events("gone", 0, 10).await.unwrap().is_empty());
        // What the node sends for it afterwards is dropped, also after the hub restarts.
        let (hub, node) = db(dir.path()).await;
        assert!(hub.is_deleted(&node, "gone"));
        assert!(put(&hub, &node, "gone", "2", line("user", "again")).await.is_empty());
        hub.store_session(&node, &session("gone", None)).await.unwrap();
        assert!(hub.session(&node, "gone").await.unwrap().is_none());

        // Retention: an old session keeps its first prompt, what had no record, and what was counted.
        hub.store_session(&node, &session("old", Some(100))).await.unwrap();
        for (id, line) in [
            ("a", json!({"type": "attachment"})),
            ("b", line("user", "fix the tests")),
            ("c", line("assistant", "Fixed.")),
            ("d", line("user", "thanks")),
        ] {
            put(&hub, &node, "old", id, line).await;
        }
        let turn = Fact { body: Some(Body::Turn(Turn { id: "t".into(), ended: None })) };
        hub.said(&node, "old", 1, vec![turn]).await.unwrap();
        let history = async || hub.history(i64::MAX, 9, &Default::default()).await.unwrap().remove(0);
        let before = history().await;
        assert_eq!((before.1.as_str(), before.0.last_reply.as_str()), ("fix the tests", "Fixed."));
        assert_eq!(before.2[0].output, 5);
        assert_eq!(hub.prune(50).await.unwrap(), 0, "ended after the cutoff: untouched");
        assert_eq!(hub.prune(200).await.unwrap(), 3);
        let left = hub.session_events("old", 0, 100).await.unwrap();
        assert_eq!(left.iter().map(|(e, r)| (e.seq, r.is_some())).collect::<Vec<_>>(), [(2, false), (5, false)]);
        assert_eq!(history().await, before);
        assert_eq!(hub.prune(200).await.unwrap(), 0, "nothing more to drop");
        // A node that sends all it has again brings none of them back.
        assert!(put(&hub, &node, "old", "c", line("assistant", "Fixed.")).await.is_empty());
        assert_eq!(history().await, before);
        // What comes later is numbered on.
        let mut later = line("user", "more");
        later["timestamp"] = "2026-12-25T00:00:00Z".into();
        assert_eq!(put(&hub, &node, "old", "e", later).await[0].event.seq, 6);
    }

    #[tokio::test]
    async fn rows_nothing_asks_for_any_more_go() {
        let dir = tempfile::tempdir().unwrap();
        let (hub, node) = db(dir.path()).await;
        hub.store_session(&node, &session("s", None)).await.unwrap();
        let now = 100 * DAY_MS;
        for days in [0, 6, 8] {
            let metrics = vec![Metric { name: "cpu.util".into(), value: 1.0 }];
            hub.store_health(&node, &HealthSample { time_ms: now - days * DAY_MS, metrics }).await.unwrap();
        }
        hub.claim_usage_alert("old", &node, now - 31 * DAY_MS).await.unwrap();
        hub.claim_usage_alert("new", &node, now - DAY_MS).await.unwrap();
        let mut answer = line("assistant", "m1");
        answer["requestId"] = "r1".into();
        put(&hub, &node, "s", "a", answer).await;
        hub.record_answer_account("r1", &node, "s", "work", now - 8 * DAY_MS).await.unwrap();
        hub.sweep(now).await.unwrap();
        assert_eq!(hub.health_since(&node, 0).await.unwrap().len(), 2);
        assert!(hub.claim_usage_alert("old", &node, now).await.unwrap(), "forgotten");
        assert!(!hub.claim_usage_alert("new", &node, now).await.unwrap());
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM answer_accounts").fetch_one(&hub.pool).await.unwrap();
        let scope = crate::stats::Scope { until_ms: i64::MAX, ..Default::default() };
        let served = hub.stats_rows(&scope).await.unwrap().served;
        assert_eq!((left, served.get("r1").map(String::as_str)), (0, Some("work")));
    }

    /// ADR-0099, as [[EXP-20261224-j0eeyq]] tried it: a parent with a fork, a fork of the fork from
    /// before its own first line, and a second fork, in each order of going.
    #[tokio::test]
    async fn forks_stay_whole_when_who_they_inherit_from_goes() {
        async fn view(hub: &Db, id: &str) -> Vec<(u64, String)> {
            let events = hub.session_events(id, 0, 100).await.unwrap();
            assert!(events.iter().all(|(e, _)| e.session == id));
            events.into_iter().map(|(e, _)| (e.seq, e.from_record)).collect()
        }
        for goes in [&["p"][..], &["a", "p"], &["p", "a"], &["p", "b", "a"], &["b", "p"]] {
            for thin in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let (hub, node) = db(dir.path()).await;
                for id in ["p", "a", "b", "c"] {
                    hub.store_session(&node, &session(id, Some(1))).await.unwrap();
                }
                for id in ["1", "2", "3", "4"] {
                    put(&hub, &node, "p", id, line("user", &format!("word{id}"))).await;
                }
                hub.inherit("a", "p", 3).await.unwrap();
                put(&hub, &node, "a", "a1", line("assistant", "fromthefork")).await;
                hub.inherit("b", "p", 2).await.unwrap();
                put(&hub, &node, "b", "b1", line("user", "b")).await;
                hub.inherit("c", "a", 4).await.unwrap();
                put(&hub, &node, "c", "c1", line("user", "c")).await;
                // The parent's line from after the point is stored for the fork that has it too.
                assert_eq!(put(&hub, &node, "a", "4", line("user", "word4")).await.len(), 1);
                assert!(put(&hub, &node, "a", "3", line("user", "word3")).await.is_empty());
                let ids = ["a", "b", "c"].into_iter().filter(|id| !goes.contains(id));
                let kept: Vec<&str> = ids.collect();
                let mut before = Vec::new();
                for id in &kept {
                    before.push(view(&hub, id).await);
                }
                if kept.contains(&"c") {
                    let seqs = [(1, "1"), (2, "2"), (3, "3"), (4, "a1"), (5, "c1")];
                    assert_eq!(*before.last().unwrap(), seqs.map(|(s, id)| (s, id.to_string())));
                }
                for id in goes {
                    if thin {
                        sqlx::query("UPDATE sessions SET ended_ms = (id <> ?1) * 100")
                            .bind(id)
                            .execute(&hub.pool)
                            .await
                            .unwrap();
                        hub.prune(50).await.unwrap();
                    } else {
                        assert_eq!(hub.delete_session(&node, id, 9).await.unwrap(), Deleted::Done);
                    }
                }
                for (id, was) in kept.iter().zip(&before) {
                    assert_eq!(view(&hub, id).await, *was, "{id} after {goes:?} went, thinned: {thin}");
                    // The lines sent again are known still, and the next comes after them.
                    for (_, name) in was {
                        assert!(put(&hub, &node, id, name, line("user", "x")).await.is_empty(), "{id} {name}");
                    }
                    let next = put(&hub, &node, id, "new", line("user", "x")).await[0].event.seq;
                    assert_eq!(next, was.last().unwrap().0 + 1);
                    assert_eq!(hub.last_line_id(id).await.unwrap(), "new");
                    assert_eq!(hub.page_start(id, "", 0, was.len() as u32).await.unwrap(), was[1].0);
                }
                // What was found in the parent is found in who holds its lines now.
                let found = hub.search("word2", 9, 1, |_| true).await.unwrap();
                assert_eq!(found.len(), usize::from(!kept.is_empty()).max(usize::from(thin)), "{goes:?} {thin}");
            }
        }
    }

    /// A fork that has said nothing yet when its parent goes numbers its first event after what it was given.
    #[tokio::test]
    async fn a_fork_with_no_event_yet_goes_on_after_what_it_was_given() {
        for thin in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let (hub, node) = db(dir.path()).await;
            for id in ["p", "f"] {
                hub.store_session(&node, &session(id, Some(1))).await.unwrap();
            }
            for n in 1..=4 {
                put(&hub, &node, "p", &format!("p{n}"), line("user", "said")).await;
            }
            hub.inherit("f", "p", 4).await.unwrap();
            if thin {
                hub.prune(100).await.unwrap();
            } else {
                assert_eq!(hub.delete_session(&node, "p", 2).await.unwrap(), Deleted::Done);
            }
            assert_eq!(put(&hub, &node, "f", "f1", line("user", "on")).await[0].event.seq, 5, "thinned: {thin}");
            let seqs: Vec<u64> = hub.session_events("f", 0, 9).await.unwrap().iter().map(|(e, _)| e.seq).collect();
            assert_eq!(seqs, [1, 2, 3, 4, 5]);
        }
    }
}
