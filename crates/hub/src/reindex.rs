//! `saarthi-hub reindex`: the harness's lines and hooks read again when their reading has got better, the
//! facts of each event put in the place of the old at the same seq, and what is kept of them made anew
//! (ADR-0101). What had no record stays as it was said: turns, requests, state, and what only a hook had
//! of a call; so does what was counted of lines that retention dropped.

use std::collections::HashMap;

use anyhow::{Result, bail};
use saarthi_harness::{Harness, NoFiles, ParseState, fact, wire};
use saarthi_proto::event::v2::{Event, Fact, RecordKind, Role, fact::Body};
use saarthi_proto::prost::Message;
use sqlx::{Row, SqliteConnection};

use crate::db::Db;
use crate::record::{Batch, place};

/// How many events are read at a time.
const PAGE: i64 = 500;

/// What a line says, for the wire and whole, with when it was written if it says.
pub(crate) fn line(harness: &dyn Harness, raw: &str, st: &mut ParseState) -> (Vec<Fact>, Vec<fact::Fact>, Option<i64>) {
    let Some(records) = harness.records() else { return Default::default() };
    let Some(line) = records.read(raw, true) else { return Default::default() };
    let facts = records.facts(&line, st);
    let written = facts.first().and_then(|f| f.time_ms);
    (wire::of_record(&line, &facts), facts, written)
}

/// Reads again the records of one session, or of all: how many were read, and how many events say
/// something else now.
pub async fn run(db: &Db, session: Option<&str>) -> Result<(usize, usize)> {
    let sessions: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT n, id, node_id, harness FROM sessions s WHERE (?1 IS NULL OR id = ?1)
         AND EXISTS (SELECT 1 FROM records r WHERE r.id > s.n << 32 AND r.id < s.n + 1 << 32) ORDER BY n",
    )
    .bind(session)
    .fetch_all(&db.pool)
    .await?;
    if let (Some(id), true) = (session, sessions.is_empty()) {
        bail!("the hub has no records of a session {id}");
    }
    let mut changed = 0;
    for (n, id, node_id, harness) in &sessions {
        let Some(harness) = saarthi_harness::named(harness) else {
            tracing::warn!(session = %id, %harness, "nothing here reads this harness's records");
            continue;
        };
        let mut tx = db.pool.begin_with("BEGIN IMMEDIATE").await?;
        changed += again(&mut tx, *n, id, node_id, harness).await?;
        tx.commit().await?;
    }
    Ok((sessions.len(), changed))
}

async fn again(c: &mut SqliteConnection, n: i64, id: &str, node_id: &str, harness: &dyn Harness) -> Result<usize> {
    // What its lines do not say: for whom an answer counts, and who paid.
    let paid: Vec<(String, bool, Option<String>)> = sqlx::query_as(
        "SELECT message_id, copy, account FROM usage_messages WHERE session_id = ?1 AND (copy OR account IS NOT NULL)",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    let counted: Vec<String> = sqlx::query_scalar(
        "SELECT message_id FROM usage_messages u WHERE session_id = ?1 AND EXISTS (SELECT 1 FROM events WHERE id = ?2 << 32 | u.seq)",
    )
    .bind(id)
    .bind(n)
    .fetch_all(&mut *c)
    .await?;
    for sql in [
        "DELETE FROM usage_messages WHERE session_id = ?1 AND EXISTS (SELECT 1 FROM events WHERE id = ?2 << 32 | seq)",
        "DELETE FROM session_prompts WHERE session_id = ?1
         AND EXISTS (SELECT 1 FROM records WHERE id >> 32 = ?2 AND kind = 1 AND name = line_id)",
        "DELETE FROM search_text WHERE ?1 <> '' AND rowid IN (SELECT id FROM events WHERE id > ?2 << 32 AND id < ?2 + 1 << 32)",
    ] {
        sqlx::query(sql).bind(id).bind(n).execute(&mut *c).await?;
    }
    crate::agents::forget(c, n).await?;
    let mut batch = Batch::new(c, node_id);
    let mut s = batch.open(id, 0).await?.expect("its own node's");
    s.given = sqlx::query_scalar::<_, i64>("SELECT coalesce(max(upto), 0) FROM given WHERE session = ?1")
        .bind(n)
        .fetch_one(&mut *batch.c)
        .await? as u64;
    let (first_prompt, last_reply) = (std::mem::take(&mut s.first_prompt), std::mem::take(&mut s.last_reply));
    // A fork's is its parent's.
    if s.chain.len() > 1 {
        s.first_prompt.clone_from(&first_prompt);
    }
    let (mut st, mut at, mut changed) = (ParseState::default(), place(n, 0), 0);
    loop {
        let rows = sqlx::query(
            "SELECT e.id, e.body, r.kind, r.name, r.body AS record FROM events e LEFT JOIN records r ON r.id = e.id
             WHERE e.id > ?1 AND e.id < ?2 ORDER BY e.id LIMIT ?3",
        )
        .bind(at)
        .bind(place(n + 1, 0))
        .bind(PAGE)
        .fetch_all(&mut *batch.c)
        .await?;
        for r in &rows {
            at = r.get("id");
            let mut event = Event::decode(r.get::<&[u8], _>("body"))?;
            event.seq = (at - place(n, 0)) as u64;
            let kind = r.get::<Option<i32>, _>("kind").and_then(|k| RecordKind::try_from(k).ok());
            let raw = || String::from_utf8_lossy(r.get::<&[u8], _>("record")).into_owned();
            let now = match kind {
                Some(RecordKind::Line) => Some(line(harness, &raw(), &mut st).0),
                Some(RecordKind::Hook) => {
                    let v = serde_json::from_str(&raw()).unwrap_or_default();
                    let hook = harness.observer().and_then(|o| o.hook(&v, &NoFiles)).unwrap_or_default();
                    Some(wire::of_hook(&hook.facts, r.get("name")))
                }
                Some(RecordKind::Agent) => {
                    let said = harness.records().and_then(|h| h.agent(r.get("name"), &raw()));
                    Some(said.iter().filter_map(wire::of_agent).collect())
                }
                _ => None,
            };
            if let Some(mut now) = now {
                keep_asked(&event.facts, &mut now);
                if now != event.facts {
                    event.facts = now;
                    changed += 1;
                    let body = Event { seq: 0, ..event.clone() }.encode_to_vec();
                    sqlx::query("UPDATE events SET body = ?2, agent = ?3 WHERE id = ?1")
                        .bind(at)
                        .bind(body)
                        .bind(crate::record::thread(&event))
                        .execute(&mut *batch.c)
                        .await?;
                }
            }
            batch.derive(&mut s, &event).await?;
        }
        if (rows.len() as i64) < PAGE {
            break;
        }
    }
    if s.first_prompt.is_empty() {
        s.first_prompt = first_prompt;
    }
    if s.last_reply.is_empty() {
        s.last_reply = last_reply;
    }
    // The node's last word stands where some of its lines are gone.
    let gone: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM usage_messages WHERE session_id = ?1 AND seq = 0)")
            .bind(id)
            .fetch_one(&mut *batch.c)
            .await?;
    s.counted = !gone && (s.counted || !counted.is_empty());
    batch.put(s);
    batch.close().await?;
    // For whoever kept what they said.
    sqlx::query("UPDATE sessions SET reading = reading + 1 WHERE n = ?1 AND ?2")
        .bind(n)
        .bind(changed > 0)
        .execute(&mut *c)
        .await?;
    // The copies first counted for nobody else are this session's again.
    let was: HashMap<&str, (bool, Option<&str>)> =
        paid.iter().map(|(m, copy, token)| (m.as_str(), (*copy, token.as_deref()))).collect();
    for message in &counted {
        let (copy, token) = was.get(message.as_str()).copied().unwrap_or_default();
        sqlx::query("UPDATE usage_messages SET copy = ?3, account = ?4 WHERE session_id = ?1 AND message_id = ?2")
            .bind(id)
            .bind(message)
            .bind(copy)
            .bind(token)
            .execute(&mut *c)
            .await?;
    }
    Ok(changed)
}

/// A message the hub knew for a prompt of the person's stays one: what it was known by is gone.
fn keep_asked(was: &[Fact], now: &mut [Fact]) {
    let asked = |id: &str| {
        was.iter().any(
            |f| matches!(&f.body, Some(Body::Item(i)) if i.id == id && i.role() == Role::User && !i.text.is_empty()),
        )
    };
    for f in now {
        if let Some(Body::Item(i)) = &mut f.body
            && crate::record::is_posted(i)
            && asked(&i.id)
        {
            crate::record::make_prompt(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::testing::put;
    use saarthi_proto::event::v1::Session;
    use saarthi_proto::event::v2::Turn;
    use serde_json::json;

    /// Everything the hub answers from, but for the events themselves.
    async fn kept(db: &Db) -> Vec<String> {
        let mut out = Vec::new();
        for sql in [
            "SELECT json_array(id, first_prompt, last_reply, usage, title, last_seq, lines) FROM sessions ORDER BY n",
            "SELECT json_array(session_id, message_id, seq, copy, output, cache_write_1h, tool_uses, account) FROM usage_messages ORDER BY 1",
            "SELECT json_array(session_id, line_id, time_ms, peer) FROM session_prompts ORDER BY 1",
            "SELECT json_array(session, id, started, ended) FROM turns ORDER BY 1",
        ] {
            out.extend(sqlx::query_scalar::<_, String>(sql).fetch_all(&db.pool).await.unwrap());
        }
        let mut found = Vec::new();
        for word in ["parser", "tests", "fixed", "asked"] {
            for h in db.search(word, 9, 1, |_| true).await.unwrap() {
                found.push(format!("{word} in {} at {}: {}", h.session.id, h.seq, h.snippet));
            }
        }
        found.sort();
        out.extend(found);
        out
    }

    /// Stored by a release that did not read it, a prompt typed during a turn is found once the record is read
    /// again, as it is when it arrives. It begins no turn of its own.
    #[tokio::test]
    async fn a_prompt_typed_during_a_turn_is_brought_back_from_the_record() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("n", "0", 1).await.unwrap();
        let s = Session { id: "p".into(), harness: "claude-code".into(), started_ms: 1, ..Default::default() };
        db.store_session(&node, &s).await.unwrap();
        put(&db, &node, "p", "1", json!({"type": "user", "message": {"content": "fix the parser"}})).await;
        let queued = json!({"type": "queued_command", "commandMode": "prompt", "origin": {"kind": "human"},
            "prompt": "and the tests"});
        put(&db, &node, "p", "2", json!({"type": "attachment", "attachment": queued})).await;
        let live = kept(&db).await;
        assert!(!live.iter().any(|l| l.starts_with(r#"["p","2","#)), "{live:#?}");
        assert!(live.iter().any(|l| l.starts_with("tests in p at 2")), "{live:#?}");
        assert_eq!(run(&db, None).await.unwrap(), (1, 0));
        assert_eq!(kept(&db).await, live);

        let body = "SELECT body FROM events WHERE id = (SELECT id FROM records WHERE name = '2')";
        let body: Vec<u8> = sqlx::query_scalar(body).fetch_one(&db.pool).await.unwrap();
        let less = Event { facts: Vec::new(), ..Event::decode(body.as_slice()).unwrap() }.encode_to_vec();
        sqlx::query("UPDATE events SET body = ?1 WHERE id = (SELECT id FROM records WHERE name = '2')")
            .bind(less)
            .execute(&db.pool)
            .await
            .unwrap();
        assert_eq!(run(&db, None).await.unwrap(), (1, 1));
        assert_eq!(kept(&db).await, live);
    }

    #[tokio::test]
    async fn reading_again_changes_nothing_but_what_reads_otherwise_now() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("n", "0", 1).await.unwrap();
        for id in ["p", "f"] {
            let s = Session {
                id: id.into(),
                harness: "claude-code".into(),
                started_ms: 1,
                ended_ms: Some(1),
                ..Default::default()
            };
            db.store_session(&node, &s).await.unwrap();
        }
        let answer = |id: &str, text: &str| {
            json!({"type": "assistant", "requestId": format!("r{id}"), "message": {"id": id, "model": "m",
                "usage": {"output_tokens": 5, "cache_creation_input_tokens": 9, "cache_creation": {"ephemeral_1h_input_tokens": 7}},
                "content": [{"type": "text", "text": text}, {"type": "tool_use", "id": format!("t{id}"), "name": "Bash", "input": {}}]}})
        };
        let peer = |text: &str| json!({"type": "user", "message": {"content": format!("Another Claude session sent a message:\n{text}")}});
        put(&db, &node, "p", "1", json!({"type": "user", "message": {"content": "fix the parser"}})).await;
        put(&db, &node, "p", "2", answer("m1", "half fixed")).await;
        put(&db, &node, "p", "3", answer("m1", "fixed")).await;
        let turn = Fact { body: Some(Body::Turn(Turn { id: "t".into(), ended: None })) };
        db.said(&node, "p", 1, vec![turn]).await.unwrap();
        db.note_sent("p", "asked from a phone", false, 1).await.unwrap();
        put(&db, &node, "p", "4", peer("asked from a phone")).await;
        put(&db, &node, "p", "5", peer("asked by another")).await;
        db.inherit("f", "p", 3).await.unwrap();
        put(&db, &node, "f", "6", json!({"type": "user", "message": {"content": "and the tests"}})).await;
        // From before forks inherited: an answer of the parent's in the fork too.
        put(&db, &node, "f", "7", answer("m1", "fixed")).await;
        db.record_answer_account("rm1", &node, "s", "work", 1).await.unwrap();
        db.sweep(i64::MAX / 2).await.unwrap();

        let before = kept(&db).await;
        assert!(before.iter().any(|l| l == r#"["p","m1",2,0,5,7,2,"work"]"#), "{before:#?}");
        assert_eq!(run(&db, None).await.unwrap(), (2, 0));
        assert_eq!(kept(&db).await, before);

        // Stored by a parser that saw less.
        for (at, body) in sqlx::query_as::<_, (i64, Vec<u8>)>(
            "SELECT id, body FROM events WHERE id IN (SELECT id FROM records WHERE name IN ('1', '3'))",
        )
        .fetch_all(&db.pool)
        .await
        .unwrap()
        {
            let less = Event { facts: Vec::new(), ..Event::decode(body.as_slice()).unwrap() }.encode_to_vec();
            sqlx::query("UPDATE events SET body = ?2 WHERE id = ?1")
                .bind(at)
                .bind(less)
                .execute(&db.pool)
                .await
                .unwrap();
        }
        sqlx::raw_sql("DELETE FROM session_prompts; UPDATE sessions SET first_prompt = 'x', last_reply = 'y'")
            .execute(&db.pool)
            .await
            .unwrap();
        let readings = async || (db.reading("p").await.unwrap(), db.reading("f").await.unwrap());
        assert_eq!(readings().await, (0, 0), "nothing said otherwise so far");
        assert_eq!(run(&db, Some("p")).await.unwrap(), (1, 2));
        assert_eq!(run(&db, Some("f")).await.unwrap(), (1, 0));
        assert_eq!(readings().await, (1, 1), "what a client kept of either is old: the fork reads its parent's");
        let after = kept(&db).await;
        let differ: Vec<_> = after.iter().filter(|l| !before.contains(l)).collect();
        // The fork's first prompt is its parent's as it was when it was forked.
        assert!(differ.len() == 1 && differ[0].starts_with(r#"["f","x","fixed""#), "{differ:#?}");

        // The parent thinned, the fork has its lines, whose prompts count for the parent alone.
        sqlx::raw_sql("UPDATE sessions SET ended_ms = 9 WHERE id = 'f'").execute(&db.pool).await.unwrap();
        db.prune(2).await.unwrap();
        let counted = async || {
            let sql = "SELECT session_id || line_id FROM session_prompts ORDER BY 1";
            sqlx::query_scalar::<_, String>(sql).fetch_all(&db.pool).await.unwrap()
        };
        assert_eq!(run(&db, None).await.unwrap(), (1, 0));
        assert_eq!(counted().await, ["f6", "p1", "p4", "p5"]);

        // What retention left is left.
        db.prune(10).await.unwrap();
        let thinned = kept(&db).await;
        assert!(run(&db, Some("p")).await.is_err(), "no records are left to read");
        assert_eq!((run(&db, None).await.unwrap(), kept(&db).await), ((0, 0), thinned));
    }
}
