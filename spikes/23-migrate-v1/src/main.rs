//! EXP-20261224-k2gsd2: `migrate`, `compare`, `carried`, `prune`. See the experiment's page.

mod compare;
mod fact;
mod facts;
mod migrate;
mod turns;

use anyhow::{Result, bail};
use sqlx::{Connection, Row};

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a[..] {
        // the days of health to keep, and whether the bodies of PreToolUse and PostToolUse stay
        ["migrate", from, to, readers, days, tool_hooks] => {
            migrate::run(from, to, readers.parse()?, days.parse()?, tool_hooks == "keep").await
        }
        ["compare", from, to] => compare::run(from, to).await,
        // the hub's own retention, over sessions that ended more than so many days before the last event
        ["prune", db, days] => {
            let db = saarthi_hub::db::Db::open(std::path::Path::new(db)).await?;
            let mut c = sqlx::SqliteConnection::connect(a[1]).await?;
            let last: i64 = sqlx::query("SELECT max(ended_ms) FROM sessions").fetch_one(&mut c).await?.get(0);
            println!("events dropped: {}", db.prune(last - days.parse::<i64>()? * 86_400_000).await?);
            Ok(())
        }
        // the rows that must outlive their lines, in both, whatever became of the lines
        ["carried", from, to] => {
            let mut c = sqlx::SqliteConnection::connect(from).await?;
            sqlx::query("ATTACH ?1 AS v2").bind(to).execute(&mut c).await?;
            for t in ["usage_messages", "session_prompts", "session_accounts", "answer_accounts", "pending"] {
                let sql = format!(
                    "SELECT (SELECT count(*) FROM (SELECT * FROM main.{t} EXCEPT SELECT * FROM v2.{t})), (SELECT count(*) FROM (SELECT * FROM v2.{t} EXCEPT SELECT * FROM main.{t})), (SELECT count(*) FROM main.{t})"
                );
                let r = sqlx::query(sqlx::AssertSqlSafe(sql)).fetch_one(&mut c).await?;
                println!("{t}: {} rows, {} lost, {} added", r.get::<i64, _>(2), r.get::<i64, _>(0), r.get::<i64, _>(1));
            }
            Ok(())
        }
        _ => bail!(
            "migrate <v1> <v2> <readers> <days of health> <keep|drop> | compare <v1> <v2> | carried <v1> <v2> | prune <db> <days>"
        ),
    }
}
