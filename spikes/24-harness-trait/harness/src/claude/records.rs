//! Where Claude Code keeps a session, and its lines (EXP-20261016-rq1402): `projects/<name>/<id>.jsonl`
//! in its config directory, and the subagents' beside it.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::restore::Restoring;
use super::{Claude, facts};
use crate::fact::Fact;
use crate::{ParseState, Place, Record, Records, Restore};

/// The lines a conversation is chained through; the others are state.
const KEPT: [&str; 4] = ["user", "assistant", "system", "attachment"];

/// What claude names a directory's project: each character but letters and digits a dash.
pub fn project_name(cwd: &str) -> String {
    cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

impl Records for Claude {
    fn path(&self, config: &Path, cwd: &str, id: &str) -> PathBuf {
        config.join("projects").join(project_name(cwd)).join(format!("{id}.jsonl"))
    }

    fn beside(&self, records: &Path) -> Option<PathBuf> {
        Some(records.with_extension("").join("subagents"))
    }

    fn read<'a>(&self, raw: &'a str, main: bool) -> Option<Record<'a>> {
        let value: Value = serde_json::from_str(raw).ok()?;
        let kind = value["type"].as_str().unwrap_or_default().to_string();
        let id = value["uuid"].as_str().unwrap_or_default().to_string();
        let kept = !id.is_empty() && KEPT.contains(&kind.as_str());
        Some(Record { raw, value, kind, id, kept, main })
    }

    fn facts(&self, record: &Record, state: &mut ParseState) -> Vec<Fact> {
        facts::facts(record, state)
    }

    fn restore(&self, to: Place) -> Box<dyn Restore> {
        Box::new(Restoring::new(to))
    }
}
