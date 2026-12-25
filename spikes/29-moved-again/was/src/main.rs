//! `was <old database>`: a line for each session, `S <node> <id>`, and under it one for each item as the core of 2743e3e
//! showed it: its role, time, whether it failed, and hashes of its tool, text, detail and diff. No text.

use anyhow::Result;
use saarthi_core::conversation::{Conversation, Role};
use saarthi_proto::event::v1::{Event, EventSource};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{Connection, Row};

fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

#[tokio::main]
async fn main() -> Result<()> {
    let path = std::env::args().nth(1).expect("a database");
    let mut c = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(path).read_only(true)).await?;
    let sessions: Vec<(String, String)> = sqlx::query_as("SELECT node_id, id FROM sessions ORDER BY rowid").fetch_all(&mut c).await?;
    for (node, id) in sessions {
        println!("S {node} {id}");
        let rows = sqlx::query("SELECT seq, time_ms, source, kind, payload, line_id FROM events WHERE node_id = ?1 AND session_id = ?2 ORDER BY seq")
            .bind(&node).bind(&id).fetch_all(&mut c).await?;
        let mut talk = Conversation::default();
        for r in &rows {
            let e = Event {
                session_id: String::new(),
                seq: r.get::<i64, _>("seq") as u64,
                time_ms: r.get("time_ms"),
                source: EventSource::from_str_name(r.get("source")).unwrap_or_default().into(),
                kind: r.get("kind"),
                payload_json: r.get("payload"),
                line_id: r.get::<Option<String>, _>("line_id").unwrap_or_default(),
            };
            let refused = e.payload_json.contains("\"isApiErrorMessage\":true");
            for i in talk.push(&e) {
                let role = match i.role {
                    Role::User => "user",
                    Role::Assistant if refused => "refused",
                    Role::Assistant => "assistant",
                    Role::Thinking => "thinking",
                    Role::Tool if i.tool == "AskUserQuestion" => "ask",
                    Role::Tool => "tool",
                    Role::ToolResult => "result",
                    Role::System if i.text == "Interrupted" => "marker",
                    Role::System => "system",
                    Role::Compaction => "compaction",
                    Role::Daemon | Role::Turn => continue,
                };
                let of = |s: &Option<String>| s.as_deref().map_or(0, hash);
                println!("{role} {} {} {} {} {} {}", i.time_ms, i.error as u8, hash(&i.tool), hash(&i.text), of(&i.detail), of(&i.diff));
            }
        }
    }
    Ok(())
}
