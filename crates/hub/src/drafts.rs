//! Draft prompts kept on the hub (phase PHS-20261214-rk9bm8 item 7): what is typed in a
//! session's box and not sent yet, one per session, shared by every client of whoever may
//! prompt it, the last write winning. A person's new-session form has one too.

use anyhow::Result;
use saarthi_proto::control::v1::Draft;
use sqlx::Row;

use crate::db::Db;

/// The most a draft holds; a longer one is refused rather than cut.
pub const MAX_BYTES: usize = 256 * 1024;

/// Where a draft is kept: a session's under its own ids, the new-session form's under the
/// person's name.
pub fn key(node_id: &str, session_id: &str, person: &str) -> (String, String) {
    if node_id.is_empty() && session_id.is_empty() {
        (String::new(), format!("new:{person}"))
    } else {
        (node_id.to_string(), session_id.to_string())
    }
}

impl Db {
    /// The draft kept under `key`, as clients name it (`node_id`, `session_id`); an empty one
    /// when there is none.
    pub async fn draft(&self, key: &(String, String), node_id: &str, session_id: &str) -> Result<Draft> {
        let row = sqlx::query("SELECT text, updated_ms, updated_by FROM drafts WHERE node_id = ?1 AND session_id = ?2")
            .bind(&key.0)
            .bind(&key.1)
            .fetch_optional(&self.pool)
            .await?;
        Ok(Draft {
            node_id: node_id.to_string(),
            session_id: session_id.to_string(),
            text: row.as_ref().map(|r| r.get("text")).unwrap_or_default(),
            updated_ms: row.as_ref().map(|r| r.get("updated_ms")).unwrap_or(0),
            by: row.as_ref().map(|r| r.get("updated_by")).unwrap_or_default(),
        })
    }

    /// All there are but the new-session forms of others than `person`, as clients name them.
    pub async fn drafts(&self, person: &str) -> Result<Vec<Draft>> {
        let form = key("", "", person).1;
        let rows = sqlx::query("SELECT * FROM drafts WHERE node_id <> '' OR session_id = ?1");
        let rows = rows.bind(&form).fetch_all(&self.pool).await?;
        let of = |r: sqlx::sqlite::SqliteRow| Draft {
            node_id: r.get("node_id"),
            session_id: Some(r.get("session_id")).filter(|id| *id != form).unwrap_or_default(),
            text: r.get("text"),
            updated_ms: r.get("updated_ms"),
            by: r.get("updated_by"),
        };
        Ok(rows.into_iter().map(of).collect())
    }

    /// Keeps `text` under `key`, or forgets the draft when it is empty.
    pub async fn set_draft(&self, key: &(String, String), text: &str, by: &str, now_ms: i64) -> Result<()> {
        if text.is_empty() {
            sqlx::query("DELETE FROM drafts WHERE node_id = ?1 AND session_id = ?2")
                .bind(&key.0)
                .bind(&key.1)
                .execute(&self.pool)
                .await?;
        } else {
            sqlx::query(
                "INSERT INTO drafts (node_id, session_id, text, updated_ms, updated_by) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (node_id, session_id) DO UPDATE SET text = excluded.text, updated_ms = excluded.updated_ms, updated_by = excluded.updated_by",
            )
            .bind(&key.0)
            .bind(&key.1)
            .bind(text)
            .bind(now_ms)
            .bind(by)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_draft_is_kept_replaced_and_forgotten_and_the_new_form_is_a_persons() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let k = key("n1", "s1", "ank");
        assert_eq!(db.draft(&k, "n1", "s1").await.unwrap().text, "");
        db.set_draft(&k, "fix the", "phone", 10).await.unwrap();
        db.set_draft(&k, "fix the tests", "tui", 20).await.unwrap();
        let d = db.draft(&k, "n1", "s1").await.unwrap();
        assert_eq!((d.text.as_str(), d.updated_ms, d.by.as_str()), ("fix the tests", 20, "tui"));
        db.set_draft(&k, "", "tui", 30).await.unwrap();
        assert_eq!(
            db.draft(&k, "n1", "s1").await.unwrap(),
            Draft { node_id: "n1".into(), session_id: "s1".into(), ..Default::default() }
        );
        assert_eq!(key("", "", "ank"), (String::new(), "new:ank".to_string()));
        assert_ne!(key("", "", "ank"), key("", "", "ana"));
    }
}
