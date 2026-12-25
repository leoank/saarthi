//! `compare <old> <new> <what was says of the old>`, `thin <old> <days>`. Counts, sizes, times and kinds, never a text.

mod compare;

use anyhow::{Result, bail};
use sqlx::sqlite::SqliteConnection;
use sqlx::{Connection, Row};

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a[..] {
        ["compare", old, new, was] => compare::run(old, new, was).await,
        ["thin", old, days] => thin(old, days.parse()?).await,
        _ => bail!("compare <old> <new> <was> | thin <old> <days>"),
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
