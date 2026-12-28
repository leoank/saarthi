//! Search across sessions (ADR-0063, phase PHS-20261117-f22kxe item 9), after atuin's: SQLite
//! FTS5 indexes that store no text, one over prompts and replies, kept as they arrive
//! (`record.rs`), one over session titles and directories. A query matches every word, the last as
//! a prefix (it may still be being typed); a session ranks by its best match, a title match
//! counting five times, and an older session lower. The snippet is cut from the matching event,
//! which the record still holds.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::Event;
use saarthi_proto::prost::Message;
use sqlx::Row;

use crate::db::{Db, session_from};
use crate::record::words_of;

/// A match in a title counts this many times one in the transcript.
const TITLE_WEIGHT: f64 = 5.0;
/// A session this many days old ranks at half its match; older, lower still.
const HALF_DAYS: f64 = 30.0;
/// The snippet's length, in characters.
const SNIPPET: usize = 160;
/// How many matching lines are read to find the best sessions.
const LINES: i64 = 500;

/// One session a search found: the session, the words around its best match in the
/// transcript (empty when only its title matched), and that line's seq (0 then).
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub session: Session,
    pub snippet: String,
    pub seq: u64,
}

/// The words of a query, lowercased.
fn words(query: &str) -> Vec<String> {
    query.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// The FTS5 query for what was typed: every word, each quoted, the last a prefix unless the
/// query ends in a space. None when there is no word in it.
pub fn fts_query(query: &str) -> Option<String> {
    let ws = words(query);
    let last = ws.len().checked_sub(1)?;
    let open = !query.ends_with(char::is_whitespace);
    Some(
        ws.iter()
            .enumerate()
            .map(|(i, w)| if i == last && open { format!("\"{w}\"*") } else { format!("\"{w}\"") })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// About `SNIPPET` characters of `text` around the first word of the query found in it,
/// whitespace flattened, with an ellipsis where it was cut.
pub fn snippet(text: &str, query: &str) -> String {
    let flat: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    let lower: Vec<char> = flat.iter().flat_map(|c| c.to_lowercase()).collect();
    // Lowercasing can change a character's length; fall back to the start when it did.
    let at = if lower.len() == flat.len() {
        words(query)
            .iter()
            .filter_map(|w| {
                let w: Vec<char> = w.chars().collect();
                lower.windows(w.len()).position(|win| win == w.as_slice())
            })
            .min()
            .unwrap_or(0)
    } else {
        0
    };
    let start = at.saturating_sub(SNIPPET / 3);
    let end = (start + SNIPPET).min(flat.len());
    let start = end.saturating_sub(SNIPPET);
    let mut s: String = flat[start..end].iter().collect();
    if start > 0 {
        s = format!("…{s}");
    }
    if end < flat.len() {
        s.push('…');
    }
    s
}

/// How much less a session counts for its age: 1 today, a half at `HALF_DAYS`.
fn freshness(last_ms: i64, now_ms: i64) -> f64 {
    let days = ((now_ms - last_ms).max(0) as f64) / 86_400_000.0;
    1.0 / (1.0 + days / HALF_DAYS)
}

impl Db {
    /// A session's title and directory as they now stand, into the index.
    pub(crate) async fn index_title(&self, session_id: &str) -> Result<()> {
        sqlx::query(
            "INSERT OR REPLACE INTO search_title (rowid, title, cwd) SELECT n, title, cwd FROM sessions WHERE id = ?1",
        )
        .bind(session_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The sessions matching `query`, that `keeps` keeps, best first. What it does not keep takes the place of nothing.
    pub async fn search(
        &self,
        query: &str,
        limit: usize,
        now_ms: i64,
        keeps: impl Fn(&Session) -> bool + Send + Sync,
    ) -> Result<Vec<Hit>> {
        let Some(q) = fts_query(query) else {
            return Ok(Vec::new());
        };
        // By their rows; none for one that is not kept.
        let mut sessions = HashMap::new();
        // Each session's best line, by the event's row: bm25 is negative, lower is better.
        let mut best: HashMap<i64, (f64, Option<i64>)> = HashMap::new();
        let mut most = LINES;
        let mut n;
        loop {
            let lines: Vec<(i64, f64)> = sqlx::query_as(
                "SELECT rowid, bm25(search_text) AS score FROM search_text WHERE search_text MATCH ?1
                 ORDER BY score LIMIT ?2",
            )
            .bind(&q)
            .bind(most)
            .fetch_all(&self.pool)
            .await?;
            self.keep(&mut sessions, lines.iter().map(|(at, _)| at >> 32), &keeps).await?;
            let kept = lines.iter().filter(|(at, _)| sessions[&(at >> 32)].is_some()).take(LINES as usize);
            n = 0;
            for (at, rank) in kept {
                best.entry(at >> 32).or_insert((*rank, Some(*at)));
                n += 1;
            }
            if n == LINES || (lines.len() as i64) < most {
                break;
            }
            most *= 10;
        }
        let titles: Vec<(i64, f64)> =
            sqlx::query_as("SELECT rowid, bm25(search_title) FROM search_title WHERE search_title MATCH ?1")
                .bind(&q)
                .fetch_all(&self.pool)
                .await?;
        self.keep(&mut sessions, titles.iter().map(|(n, _)| *n), &keeps).await?;
        for (n, rank) in titles {
            let e = best.entry(n).or_insert((0.0, None));
            e.0 = e.0.min(rank * TITLE_WEIGHT);
        }
        // Whoever pages beyond those of the best lines gets to the others after them, and to each session once.
        let mut rest: HashMap<i64, (f64, Option<i64>)> = HashMap::new();
        if n == LINES && best.len() < limit {
            let lines: Vec<(i64, f64)> = sqlx::query_as(
                "SELECT rowid, bm25(search_text) AS score FROM search_text WHERE search_text MATCH ?1 ORDER BY score",
            )
            .bind(&q)
            .fetch_all(&self.pool)
            .await?;
            self.keep(&mut sessions, lines.iter().map(|(at, _)| at >> 32), &keeps).await?;
            for (at, rank) in lines.iter().filter(|(at, _)| !best.contains_key(&(at >> 32))) {
                rest.entry(at >> 32).or_insert((*rank, Some(*at)));
            }
        }
        let mut ranked = Vec::new();
        for some in [best, rest] {
            let mut those = Vec::new();
            for (n, (rank, at)) in some {
                let Some(session) = sessions.remove(&n).flatten() else { continue };
                let last = session.ended_ms.unwrap_or(now_ms);
                those.push((rank * freshness(last, now_ms), session, at));
            }
            those.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
            ranked.append(&mut those);
        }
        let mut hits = Vec::new();
        for (_, session, at) in ranked.into_iter().take(limit) {
            let body: Option<Vec<u8>> =
                sqlx::query_scalar("SELECT body FROM events WHERE id = ?1").bind(at).fetch_optional(&self.pool).await?;
            let (snippet, seq) = match (body, at) {
                (Some(body), Some(at)) => {
                    (snippet(&words_of(&Event::decode(&*body)?).join("\n"), query), at as u64 & 0xffff_ffff)
                }
                _ => Default::default(),
            };
            hits.push(Hit { session, snippet, seq });
        }
        Ok(hits)
    }

    /// Adds the sessions of these rows to `known`, none for each that `keeps` does not keep or that is not there.
    async fn keep(
        &self,
        known: &mut HashMap<i64, Option<Session>>,
        rows: impl Iterator<Item = i64>,
        keeps: impl Fn(&Session) -> bool,
    ) -> Result<()> {
        let new: HashSet<i64> = rows.filter(|n| !known.contains_key(n)).collect();
        let found = sqlx::query("SELECT * FROM sessions WHERE n IN (SELECT value FROM json_each(?1))")
            .bind(serde_json::to_string(&new)?)
            .fetch_all(&self.pool)
            .await?;
        known.extend(new.into_iter().map(|n| (n, None)));
        known.extend(found.iter().map(|r| (r.get("n"), Some(session_from(r)).filter(&keeps))));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::testing::put;
    use saarthi_proto::event::v2::{Fact, State, Title, fact::Body};
    use serde_json::json;

    async fn titled(db: &Db, node: &str, id: &str, text: &str) {
        let title = Some(Title { text: text.into(), source: "ai-title".into() });
        let body = Some(Body::State(State { title, ..Default::default() }));
        db.said(node, id, 1, vec![Fact { body }]).await.unwrap();
    }

    #[test]
    fn queries_take_every_word_and_the_last_as_a_prefix() {
        assert_eq!(fts_query("Fix the pars").as_deref(), Some(r#""fix" "the" "pars"*"#));
        assert_eq!(fts_query("parser ").as_deref(), Some(r#""parser""#));
        assert_eq!(fts_query(r#"a"b OR c*"#).as_deref(), Some(r#""a" "b" "or" "c"*"#));
        assert_eq!(fts_query(" -- "), None);
    }

    #[test]
    fn a_snippet_is_cut_around_the_match() {
        let text = format!("{} the parser now handles tabs {}", "lead ".repeat(40), "tail ".repeat(40));
        let s = snippet(&text, "parser");
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains("the parser now handles tabs"), "{s}");
        assert_eq!(snippet("short text", "nothing"), "short text");
    }

    fn line(kind: &str, text: &str) -> serde_json::Value {
        let content = if kind == "user" { json!(text) } else { json!([{"type": "text", "text": text}]) };
        json!({"type": kind, "message": {"role": kind, "content": content}})
    }

    #[tokio::test]
    async fn sessions_are_found_by_their_words_and_titles_best_and_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("n", "0", 1).await.unwrap();
        let now = 400 * 86_400_000;
        for (id, ended_days, title) in [("old", 300, ""), ("new", 399, ""), ("titled", 399, "Parser rework")] {
            let s = Session {
                id: id.into(),
                cwd: format!("/w/{id}"),
                started_ms: 1,
                ended_ms: Some(ended_days * 86_400_000),
                ..Default::default()
            };
            db.store_session(&node, &s).await.unwrap();
            if !title.is_empty() {
                titled(&db, &node, id, title).await;
            }
        }
        for (id, session, line) in [
            ("1", "old", line("user", "fix the parser for tabs")),
            ("2", "new", line("user", "fix the parser for tabs")),
            ("3", "new", line("assistant", "Fixed: the parser now handles tabs.")),
            ("4", "titled", line("user", "something else entirely")),
            // Neither a tool's result nor a compaction's summary is searched (EXP-20261128-rjdjkt).
            (
                "5",
                "titled",
                json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "tabs"}]}}),
            ),
            (
                "6",
                "titled",
                json!({"type": "user", "isCompactSummary": true, "message": {"content": "the parser, tabs"}}),
            ),
        ] {
            put(&db, &node, session, id, line).await;
        }

        let all = |_: &Session| true;
        let hits = db.search("parse", 10, now, |s: &Session| s.node_id == node).await.unwrap();
        let ids: Vec<&str> = hits.iter().map(|h| h.session.id.as_str()).collect();
        // The title counts five times; of the same words, the newer session first.
        assert_eq!(ids, ["titled", "new", "old"]);
        assert_eq!(hits[0].seq, 0);
        assert!(hits[1].snippet.contains("parser"), "{}", hits[1].snippet);
        assert_eq!(db.search("parser tabs", 10, now, all).await.unwrap().len(), 2);
        assert!(db.search("nothing like it", 10, now, all).await.unwrap().is_empty());
        // Only what the filter keeps: these were all started at their machine.
        let by = |l: &str| {
            let filter = crate::db::Filter { launched_by: l.into(), ..Default::default() };
            move |s: &Session| filter.matches(s)
        };
        assert_eq!(db.search("parser tabs", 10, now, by("node:")).await.unwrap().len(), 2);
        assert!(db.search("parser tabs", 10, now, by("client:")).await.unwrap().is_empty());
        // What a fork inherits is found in the session that wrote it, its own in itself.
        let copy = Session { id: "copy".into(), harness: "h".into(), started_ms: 1, ..Default::default() };
        db.store_session(&node, &copy).await.unwrap();
        db.inherit("copy", "new", 2).await.unwrap();
        put(&db, &node, "copy", "2", line("user", "fix the parser for tabs")).await;
        put(&db, &node, "copy", "7", line("user", "now the spaces too")).await;
        let ids: Vec<String> =
            db.search("parser tabs", 10, now, all).await.unwrap().into_iter().map(|h| h.session.id).collect();
        assert!(!ids.contains(&"copy".to_string()), "{ids:?}");
        let hit = &db.search("spaces", 10, now, all).await.unwrap()[0];
        assert_eq!((hit.session.id.as_str(), hit.seq), ("copy", 3));
        // A title that changes is found by its new words.
        titled(&db, &node, "old", "Tab handling").await;
        assert_eq!(db.search("handling", 10, now, all).await.unwrap()[0].session.id, "old");
    }
}
