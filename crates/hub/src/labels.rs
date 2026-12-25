//! Labels on sessions, a general tagging (ADR-0088): an app's labels set at a spawn
//! (`job=1234`, phase PHS-20261126-f3e51h item 5) and anyone's set later on any session, one
//! set of keys and values; and rules that label every session under a directory, so the
//! sessions started at a terminal are tagged too (`project=saarthi` for `~/workspace/saarthi`).
//! A rule gives only the keys a session has none of: a label set by hand wins.

use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use saarthi_proto::control::v1::LabelRule;
use sqlx::Row;

use crate::db::Db;

/// The most labels a session carries, as on a spawn.
pub const MAX_LABELS: usize = 16;

/// A change that would leave a session more than [`MAX_LABELS`].
#[derive(Debug)]
pub struct TooMany;

impl std::fmt::Display for TooMany {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "at most {MAX_LABELS} labels on a session")
    }
}

impl std::error::Error for TooMany {}

/// Gives `labels` the keys of `given` it lacks, while it has room; whether it changed.
fn fill(labels: &mut HashMap<String, String>, given: &HashMap<String, String>) -> bool {
    let before = labels.len();
    let mut keys: Vec<&String> = given.keys().collect();
    keys.sort();
    for k in keys {
        if labels.len() >= MAX_LABELS {
            break;
        }
        labels.entry(k.clone()).or_insert_with(|| given[k].clone());
    }
    labels.len() != before
}

/// Whether `cwd` is `prefix` or under it.
pub fn under(cwd: &str, prefix: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    !prefix.is_empty() && (cwd == prefix || cwd.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/')))
}

/// The labels the rules give a session in `cwd`: a longer prefix wins a key over a shorter.
pub fn from_rules(rules: &[LabelRule], cwd: &str) -> HashMap<String, String> {
    let mut matching: Vec<&LabelRule> = rules.iter().filter(|r| under(cwd, &r.cwd_prefix)).collect();
    matching.sort_by_key(|r| r.cwd_prefix.len());
    let mut out = HashMap::new();
    for r in matching {
        out.extend(r.labels.clone());
    }
    out
}

impl Db {
    pub async fn label_rules(&self) -> Result<Vec<LabelRule>> {
        let rows =
            sqlx::query("SELECT id, cwd_prefix, labels, set_by, set_ms FROM label_rules ORDER BY cwd_prefix, id")
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .iter()
            .map(|r| LabelRule {
                id: r.get("id"),
                cwd_prefix: r.get("cwd_prefix"),
                labels: serde_json::from_str(r.get("labels")).unwrap_or_default(),
                set_by: r.get("set_by"),
                set_ms: r.get("set_ms"),
            })
            .collect())
    }

    /// Stores a rule under its id, replacing one there, and gives its labels to the sessions
    /// already under its directory that lack them; how many it changed.
    pub async fn set_label_rule(&self, rule: &LabelRule) -> Result<u32> {
        sqlx::query(
            "INSERT OR REPLACE INTO label_rules (id, cwd_prefix, labels, set_by, set_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(&rule.id)
        .bind(rule.cwd_prefix.trim_end_matches('/'))
        .bind(serde_json::to_string(&rule.labels.iter().collect::<BTreeMap<_, _>>())?)
        .bind(&rule.set_by)
        .bind(rule.set_ms)
        .execute(&self.pool)
        .await?;
        let labelled = self.labelled_by(rule).await?;
        for (node_id, id, labels) in &labelled {
            self.write_labels(node_id, id, labels).await?;
        }
        Ok(labelled.len() as u32)
    }

    /// How many sessions a rule would give a label.
    pub async fn would_label(&self, rule: &LabelRule) -> Result<u32> {
        Ok(self.labelled_by(rule).await?.len() as u32)
    }

    /// The sessions there are under a rule's directory that lack labels of it, each with its node and all its
    /// labels with those.
    async fn labelled_by(&self, rule: &LabelRule) -> Result<Vec<(String, String, HashMap<String, String>)>> {
        let rows = sqlx::query("SELECT node_id, id, cwd, labels FROM sessions WHERE cwd = ?1 OR substr(cwd, 1, length(?1) + 1) = ?1 || '/'")
            .bind(rule.cwd_prefix.trim_end_matches('/'))
            .fetch_all(&self.pool)
            .await?;
        let mut out = Vec::new();
        for r in rows {
            let mut labels: HashMap<String, String> = serde_json::from_str(r.get("labels")).unwrap_or_default();
            if fill(&mut labels, &rule.labels) {
                out.push((r.get("node_id"), r.get("id"), labels));
            }
        }
        Ok(out)
    }

    pub async fn delete_label_rule(&self, id: &str) -> Result<bool> {
        let done = sqlx::query("DELETE FROM label_rules WHERE id = ?1").bind(id).execute(&self.pool).await?;
        Ok(done.rows_affected() > 0)
    }

    /// Gives a session first stored now the rules' labels it lacks.
    pub(crate) async fn label_by_rules(&self, node_id: &str, id: &str, cwd: &str) -> Result<()> {
        let rules = self.label_rules().await?;
        let given = from_rules(&rules, cwd);
        if given.is_empty() {
            return Ok(());
        }
        let Some(s) = self.session(node_id, id).await? else { return Ok(()) };
        let mut labels = s.labels;
        if fill(&mut labels, &given) {
            self.write_labels(node_id, id, &labels).await?;
        }
        Ok(())
    }

    /// Sets and removes labels on sessions, on all or none; the labels of each after, or None when the hub lacks
    /// one of them.
    pub async fn set_labels(
        &self,
        ids: &[&str],
        set: &HashMap<String, String>,
        remove: &[String],
    ) -> Result<Option<Vec<HashMap<String, String>>>> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let mut all = Vec::new();
        for id in ids {
            let text: Option<String> = sqlx::query_scalar("SELECT labels FROM sessions WHERE id = ?1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
            let Some(text) = text else { return Ok(None) };
            let mut labels: HashMap<String, String> = serde_json::from_str(&text).unwrap_or_default();
            for k in remove {
                labels.remove(k);
            }
            labels.extend(set.clone());
            if labels.len() > MAX_LABELS {
                anyhow::bail!(TooMany);
            }
            sqlx::query("UPDATE sessions SET labels = ?2 WHERE id = ?1")
                .bind(id)
                .bind(serde_json::to_string(&labels.iter().collect::<BTreeMap<_, _>>())?)
                .execute(&mut *tx)
                .await?;
            all.push(labels);
        }
        tx.commit().await?;
        Ok(Some(all))
    }

    async fn write_labels(&self, node_id: &str, id: &str, labels: &HashMap<String, String>) -> Result<()> {
        let text = serde_json::to_string(&labels.iter().collect::<BTreeMap<_, _>>())?;
        sqlx::query("UPDATE sessions SET labels = ?3 WHERE node_id = ?1 AND id = ?2")
            .bind(node_id)
            .bind(id)
            .bind(&text)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v1::Session;

    fn rule(id: &str, prefix: &str, labels: &[(&str, &str)]) -> LabelRule {
        LabelRule {
            id: id.into(),
            cwd_prefix: prefix.into(),
            labels: labels.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            set_by: "ctl".into(),
            set_ms: 1,
        }
    }

    #[test]
    fn a_directory_is_under_itself_and_its_children_only() {
        assert!(
            under("/w/app", "/w/app")
                && under("/w/app/src", "/w/app/")
                && !under("/w/apple", "/w/app")
                && !under("/w", "")
        );
        let rules =
            [rule("a", "/w", &[("project", "work"), ("team", "x")]), rule("b", "/w/app", &[("project", "app")])];
        let got = from_rules(&rules, "/w/app/crates");
        assert_eq!((got["project"].as_str(), got["team"].as_str()), ("app", "x"));
    }

    #[tokio::test]
    async fn rules_label_new_and_stored_sessions_and_a_label_set_by_hand_wins() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("hub.db")).await.unwrap();
        let (node, _) = db.register_node("mac", "0.1.0", 1).await.unwrap();
        let s = |id: &str, cwd: &str| Session { id: id.into(), cwd: cwd.into(), ..Default::default() };
        db.store_session(&node, &s("old", "/w/app/sub")).await.unwrap();
        db.store_session(&node, &s("hand", "/w/app")).await.unwrap();
        db.set_labels(&["hand"], &[("project".into(), "mine".into())].into(), &[]).await.unwrap();
        db.store_session(&node, &s("other", "/w/apple")).await.unwrap();
        assert_eq!(db.set_label_rule(&rule("app", "/w/app/", &[("project", "app")])).await.unwrap(), 1);
        let labels = |id: &str| {
            let db = db.clone();
            let node = node.clone();
            let id = id.to_string();
            async move { db.session(&node, &id).await.unwrap().unwrap().labels }
        };
        assert_eq!(labels("old").await.get("project").map(String::as_str), Some("app"));
        assert_eq!(labels("hand").await.get("project").map(String::as_str), Some("mine"));
        assert!(labels("other").await.is_empty());
        // A session first stored now.
        db.store_session(&node, &s("new", "/w/app")).await.unwrap();
        assert_eq!(labels("new").await.get("project").map(String::as_str), Some("app"));
        // Removed and changed by hand.
        let after =
            db.set_labels(&["new"], &[("job".into(), "7".into())].into(), &["project".into()]).await.unwrap().unwrap();
        assert_eq!(after, [[("job".to_string(), "7".to_string())].into()]);
        assert!(db.set_labels(&["new", "nope"], &HashMap::new(), &[]).await.unwrap().is_none());
        // Over the limit: refused, and nothing written; a rule fills only what room is left.
        let many: HashMap<String, String> = (0..16).map(|i| (format!("k{i:02}"), "v".to_string())).collect();
        let err = db.set_labels(&["new"], &many, &[]).await.unwrap_err();
        assert!(err.downcast_ref::<TooMany>().is_some());
        assert_eq!(labels("new").await.len(), 1);
        let fifteen: HashMap<String, String> = (0..15).map(|i| (format!("k{i:02}"), "v".to_string())).collect();
        db.set_labels(&["new"], &fifteen, &[]).await.unwrap();
        db.set_label_rule(&rule("wide", "/w", &[("a", "1"), ("b", "2")])).await.unwrap();
        assert_eq!(labels("new").await.len(), 16);
        let prefixes: Vec<String> = db.label_rules().await.unwrap().into_iter().map(|r| r.cwd_prefix).collect();
        assert_eq!(prefixes, ["/w", "/w/app"]);
        assert!(db.delete_label_rule("app").await.unwrap());
    }
}
