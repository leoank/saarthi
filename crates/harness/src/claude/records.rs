//! Where Claude Code keeps a session, and its lines (EXP-20261016-rq1402): `projects/<name>/<id>.jsonl`
//! in its config directory, and the subagents' beside it.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::restore::{self, Restoring};
use super::{Claude, agents, facts};
use crate::fact::Fact;
use crate::{ParseState, Place, Record, Records, Restore, Rewrite};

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

    fn all(&self, config: &Path) -> Vec<PathBuf> {
        let within = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
        let projects = within(config.join("projects"));
        projects.flat_map(within).filter(|f| f.extension().is_some_and(|e| e == "jsonl")).collect()
    }

    fn beside(&self, records: &Path) -> Option<PathBuf> {
        Some(records.with_extension("").join("subagents"))
    }

    fn read<'a>(&self, raw: &'a str, main: bool) -> Option<Record<'a>> {
        let value: Value = serde_json::from_str(raw).ok()?;
        let kind = value["type"].as_str().unwrap_or_default().to_string();
        let id = value["uuid"].as_str().unwrap_or_default().to_string();
        let kept = !id.is_empty() && KEPT.contains(&kind.as_str());
        let spoken = matches!(kind.as_str(), "user" | "assistant");
        // A subagent's line, wherever it was kept.
        let main = main && value["isSidechain"] != true;
        Some(Record { raw, value, kind, id, kept, main, spoken })
    }

    fn facts(&self, record: &Record, state: &mut ParseState) -> Vec<Fact> {
        facts::facts(record, state)
    }

    fn agent_of(&self, file: &Path) -> Option<String> {
        agents::of_file(file)
    }

    fn agent(&self, id: &str, said: &str) -> Option<Fact> {
        agents::in_file(id, said)
    }

    fn cwd(&self, raw: &str) -> Option<String> {
        if !raw.contains("\"cwd\"") {
            return None;
        }
        serde_json::from_str::<Value>(raw).ok()?["cwd"].as_str().map(str::to_string)
    }

    fn memory(&self, config: &Path, project: &Path) -> Option<PathBuf> {
        Some(config.join("projects").join(project_name(&project.to_string_lossy())).join("memory"))
    }

    fn project(&self, raw: &str) -> Option<String> {
        restore::recorded_memory(raw)
    }

    fn prompt(&self, raw: &str) -> Option<String> {
        restore::recorded_prompt(raw)
    }

    fn unprompted(&self) -> Rewrite {
        let mut left = Default::default();
        Box::new(move |raw| restore::unprompted(raw, &mut left))
    }

    fn restore(&self, to: Place) -> Box<dyn Restore> {
        Box::new(Restoring::new(to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_a_conversation_is_chained_through_are_kept_and_the_rest_are_state() {
        let kept = |raw: &str| Claude.read(raw, true).is_some_and(|r| r.kept);
        assert!(kept(r#"{"type":"user","uuid":"a","message":{"role":"user","content":"hi"}}"#));
        assert!(kept(r#"{"type":"system","subtype":"turn_duration","uuid":"b","durationMs":5}"#));
        assert!(kept(r#"{"type":"attachment","uuid":"c","attachment":{"type":"environment"}}"#));
        assert!(!kept(r#"{"type":"last-prompt","sessionId":"s1","lastPrompt":"hi"}"#));
        assert!(Claude.read("not json", true).is_none());
    }

    #[test]
    fn a_session_s_file_is_named_by_its_directory() {
        let p = Claude.path(Path::new("/h/.claude"), "/Users/ank/work.dir", "abc");
        assert_eq!(p, Path::new("/h/.claude/projects/-Users-ank-work-dir/abc.jsonl"));
        assert_eq!(Claude.beside(&p).unwrap(), Path::new("/h/.claude/projects/-Users-ank-work-dir/abc/subagents"));
        let memory = Claude.memory(Path::new("/c"), Path::new("/gone/a.b"));
        assert_eq!(memory.unwrap(), Path::new("/c/projects/-gone-a-b/memory"));
    }
}
