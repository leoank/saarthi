//! The question a session has open at its terminal once the node's hold on it has ended (phase
//! PHS-20261214-rk9bm8 item 27, EXP-20261216-qbhtsh), from the end of its records.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use saarthi_harness::fact::{Body, ToolKind, ToolStatus};
use saarthi_harness::{ParseState, Question, Records};

/// How much of the records' end is read for a question still open: one asked earlier is
/// answered or forgotten.
const TAIL_BYTES: u64 = 4 << 20;

/// The id and the questions of the last question call that has no result yet; none when every one
/// asked has been answered.
pub fn open_questions(records: &dyn Records, file: &Path) -> Option<(String, Vec<Question>)> {
    let mut f = std::fs::File::open(file).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES))).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut state = ParseState::default();
    let mut open: Option<(String, Vec<Question>)> = None;
    for line in text.lines() {
        let Some(record) = records.read(line, true) else { continue };
        for fact in records.facts(&record, &mut state) {
            let Body::Item(item) = fact.body else { continue };
            let Some(tool) = item.tool else { continue };
            if tool.kind == ToolKind::Ask && tool.status == ToolStatus::Running {
                open = Some((item.id, tool.questions));
            } else if open.as_ref().is_some_and(|(id, _)| *id == item.id) {
                open = None;
            }
        }
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_harness::claude::Claude;
    use serde_json::json;

    #[test]
    fn the_open_question_is_the_last_one_without_a_result() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let ask = |id: &str, q: &str| {
            json!({"type": "assistant", "uuid": format!("a-{id}"), "message": {"content": [{"type": "tool_use", "id": id, "name": "AskUserQuestion", "input": {"questions": [{"question": q}]}}]}}).to_string()
        };
        let result = |id: &str| {
            json!({"type": "user", "uuid": format!("r-{id}"), "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "answered"}]}}).to_string()
        };
        std::fs::write(&path, format!("{}\n{}\n", ask("a", "first"), result("a"))).unwrap();
        assert_eq!(open_questions(&Claude, &path), None, "answered");
        std::fs::write(&path, format!("{}\n{}\n{}\n", ask("a", "first"), result("a"), ask("b", "second"))).unwrap();
        let (id, questions) = open_questions(&Claude, &path).unwrap();
        assert_eq!((id.as_str(), questions[0].text.as_str()), ("b", "second"));
    }
}
