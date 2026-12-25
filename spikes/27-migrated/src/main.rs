//! `compare <old> <new>`, `thin <old> <days>`, `disk <dir> <n>`. Counts, sizes, times and kinds, never a text.

mod compare;

use std::path::Path;
use std::time::Instant;

use anyhow::{Result, bail};
use saarthi_hub::db::Db;
use saarthi_hub::record::Arrival;
use saarthi_proto::event::v2::{Event, Record, RecordKind};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteJournalMode};
use sqlx::{Connection, Row};

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a[..] {
        ["compare", old, new] => compare::run(old, new).await,
        ["thin", old, days] => thin(old, days.parse()?).await,
        ["disk", dir, n] => disk(Path::new(dir), n.parse()?).await,
        _ => bail!("compare <old> <new> | thin <old> <days> | disk <dir> <n>"),
    }
}

/// The old hub's own retention (`keep.rs` of 0.29), over sessions that ended so many days before the last.
async fn thin(path: &str, days: i64) -> Result<()> {
    let mut c = SqliteConnection::connect(path).await?;
    let last: i64 = sqlx::query("SELECT max(ended_ms) FROM sessions").fetch_one(&mut c).await?.get(0);
    let old: Vec<(String, String)> = sqlx::query_as("SELECT node_id, id FROM sessions WHERE ended_ms < ?1")
        .bind(last - days * 86_400_000)
        .fetch_all(&mut c)
        .await?;
    let mut dropped = 0;
    for (node, id) in &old {
        dropped += sqlx::query(
            "DELETE FROM events WHERE node_id = ?1 AND session_id = ?2 AND rowid NOT IN (
               SELECT rowid FROM (SELECT rowid FROM events WHERE node_id = ?1 AND session_id = ?2 AND source = 'EVENT_SOURCE_DAEMON' AND kind = 'usage' ORDER BY seq DESC LIMIT 1)
               UNION SELECT rowid FROM (SELECT rowid FROM events WHERE node_id = ?1 AND session_id = ?2 AND source = 'EVENT_SOURCE_DAEMON' AND kind = 'meta' ORDER BY seq DESC LIMIT 1)
               UNION SELECT rowid FROM (SELECT rowid FROM events WHERE node_id = ?1 AND session_id = ?2 AND source = 'EVENT_SOURCE_TRANSCRIPT' AND kind = 'user' ORDER BY seq LIMIT 20))",
        )
        .bind(node)
        .bind(id)
        .execute(&mut c)
        .await?
        .rows_affected();
    }
    println!("{} sessions thinned, {dropped} events dropped", old.len());
    Ok(())
}

/// `n` lines of 3 KB stored one to a commit and 500 to a commit, by today's code; and one to a commit the way
/// the old hub did, by its own statement and tables with their triggers. On a new file in `dir` each time.
async fn disk(dir: &Path, n: usize) -> Result<()> {
    let pad = "x".repeat(3_000);
    let line = |i: usize| format!(r#"{{"type":"assistant","uuid":"u{i}","pad":"{pad}","message":{{"id":"m{i}","model":"m","content":[],"usage":{{"output_tokens":1}}}}}}"#);
    let path = dir.join("disk.db");
    let clear = || ["", "-wal", "-shm"].iter().for_each(|s| drop(std::fs::remove_file(format!("{}{s}", path.display()))));
    let say = |what: &str, n: usize, t: Instant| {
        let s = t.elapsed().as_secs_f64();
        println!("{what}: {n} events in {s:.2} s, {:.0} a second, {:.2} ms each", n as f64 / s, 1000.0 * s / n as f64);
    };
    clear();
    let options = SqliteConnectOptions::new().filename(&path).create_if_missing(true).journal_mode(SqliteJournalMode::Wal);
    let mut c = SqliteConnection::connect_with(&options).await?;
    sqlx::migrate!("../../crates/hub/migrations-v1").run(&mut c).await?;
    sqlx::query("INSERT INTO nodes (id, name, version, first_seen_ms, last_seen_ms) VALUES ('n', 'n', '0', 1, 1)").execute(&mut c).await?;
    let t = Instant::now();
    for i in 0..n {
        sqlx::query("INSERT INTO events (node_id, seq, session_id, time_ms, source, kind, payload, line_id) VALUES ('n', ?1, 's', 1, 'EVENT_SOURCE_TRANSCRIPT', 'assistant', ?2, ?3) ON CONFLICT DO NOTHING")
            .bind(i as i64 + 1).bind(line(i)).bind(format!("u{i}")).execute(&mut c).await?;
    }
    say("the old hub's statement, one to a commit", n, t);
    c.close().await?;
    for size in [1, 500] {
        clear();
        let db = Db::open(&path).await?;
        let (node, _) = db.register_node("n", "0", 1).await?;
        let all = if size == 1 { n } else { n * 10 };
        let t = Instant::now();
        for from in (0..all).step_by(size) {
            let arrival = |i: usize| {
                let record = Record { kind: RecordKind::Line.into(), id: format!("u{i}"), body: line(i).into() };
                let event = Event { session: "s".into(), time_ms: 1, ..Default::default() };
                Arrival { link_seq: i as u64 + 1, event, record: Some(record) }
            };
            db.ingest(&node, (from..(from + size).min(all)).map(arrival).collect()).await?;
        }
        say(&format!("today's, {size} to a commit"), all, t);
    }
    clear();
    Ok(())
}
