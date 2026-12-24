//! Answering Claude Code's AskUserQuestion dialog by keys, for a session under `saarthi run`
//! once the node's hold on its hook has ended and the dialog waits at the terminal (phase
//! PHS-20261214-rk9bm8 item 27, EXP-20261216-qbhtsh). From the dialog as it opens, question
//! by question: a single-select's pick is its option's number, which moves on; words of the
//! person's own are the last option's number ("Type something else"), the words and Enter,
//! which moves on; a multi-select's picks are their numbers, then → to move on. After the
//! last question the Submit tab is reached, and Enter submits.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

/// How much of a transcript's end is read for a question still open: one asked earlier is
/// answered or forgotten.
const TAIL_BYTES: u64 = 4 << 20;

/// The id and the questions of the transcript's last AskUserQuestion that has no result yet, as
/// its input names them; None when every question asked has been answered.
pub fn open_question(transcript: &Path) -> Option<(String, Value)> {
    let mut f = std::fs::File::open(transcript).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES))).ok()?;
    let mut text = String::new();
    f.read_to_string(&mut text).ok()?;
    let mut open: Option<(String, Value)> = None;
    for line in text.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        for b in v["message"]["content"].as_array().into_iter().flatten() {
            match b["type"].as_str() {
                Some("tool_use") if b["name"] == "AskUserQuestion" => {
                    open = Some((b["id"].as_str().unwrap_or_default().to_string(), b["input"]["questions"].clone()));
                }
                Some("tool_result") if open.as_ref().is_some_and(|(id, _)| b["tool_use_id"] == id.as_str()) => {
                    open = None
                }
                _ => {}
            }
        }
    }
    open
}

/// The keys that give `answers` (question text to the picked labels, or one answer in the
/// person's own words) to `questions` as the dialog opens: one string per step, typed in turn.
pub fn keys(questions: &Value, answers: &HashMap<String, Vec<String>>) -> Result<Vec<String>, String> {
    let qs = questions.as_array().filter(|q| !q.is_empty()).ok_or("no question to answer")?;
    let mut out = Vec::new();
    for q in qs {
        let text = q["question"].as_str().unwrap_or_default();
        let labels: Vec<&str> =
            q["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str()).collect();
        // the options, and "Type something else" after them, are picked by one digit each
        if labels.len() + 1 > 9 {
            return Err(format!("{text:?} has more options than its keys can pick: answer it at its terminal"));
        }
        let picks = answers.get(text).filter(|a| !a.is_empty()).ok_or_else(|| format!("no answer to {text:?}"))?;
        let number = |label: &str| labels.iter().position(|l| *l == label).map(|i| (i + 1).to_string());
        if q["multiSelect"].as_bool() == Some(true) {
            for p in picks {
                out.push(number(p).ok_or_else(|| {
                    format!("{p:?} is not an option of {text:?}; words of your own there are answered at its terminal")
                })?);
            }
            out.push("\u{1b}[C".into());
        } else {
            let [pick] = picks.as_slice() else {
                return Err(format!("{text:?} takes one answer"));
            };
            match number(pick) {
                Some(n) => out.push(n),
                None => {
                    if pick.trim().is_empty() || pick.chars().any(char::is_control) {
                        return Err("an answer in your own words is one line of text".into());
                    }
                    out.push((labels.len() + 1).to_string());
                    out.push(pick.clone());
                    out.push("\r".into());
                }
            }
        }
    }
    // the Submit tab, its first choice "Submit answers"
    out.push("\r".into());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn questions() -> Value {
        json!([
            {"question": "Pick a fruit", "multiSelect": false, "options": [{"label": "Apple"}, {"label": "Banana"}, {"label": "Cherry"}]},
            {"question": "Pick colours", "multiSelect": true, "options": [{"label": "Red"}, {"label": "Green"}, {"label": "Blue"}]}
        ])
    }

    fn answers(pairs: &[(&str, &[&str])]) -> HashMap<String, Vec<String>> {
        pairs.iter().map(|(q, a)| (q.to_string(), a.iter().map(|s| s.to_string()).collect())).collect()
    }

    /// The two rounds of EXP-20261216-qbhtsh, as the keys that gave them.
    #[test]
    fn answers_become_the_keys_the_dialog_took() {
        let k =
            keys(&questions(), &answers(&[("Pick a fruit", &["Banana"]), ("Pick colours", &["Red", "Blue"])])).unwrap();
        assert_eq!(k, ["2", "1", "3", "\u{1b}[C", "\r"]);
        let k = keys(&questions(), &answers(&[("Pick a fruit", &["Mango"]), ("Pick colours", &["Green"])])).unwrap();
        assert_eq!(k, ["4", "Mango", "\r", "2", "\u{1b}[C", "\r"]);
    }

    #[test]
    fn what_the_keys_cannot_give_is_refused() {
        assert!(keys(&questions(), &answers(&[("Pick a fruit", &["Apple"])])).unwrap_err().contains("no answer to"));
        let own_multi =
            keys(&questions(), &answers(&[("Pick a fruit", &["Apple"]), ("Pick colours", &["Teal"])])).unwrap_err();
        assert!(own_multi.contains("at its terminal"), "{own_multi}");
        assert!(keys(&questions(), &answers(&[("Pick a fruit", &["a\nb"]), ("Pick colours", &["Red"])])).is_err());
    }

    #[test]
    fn the_open_question_is_the_last_one_without_a_result() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let ask = |id: &str, q: &str| {
            json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": "AskUserQuestion", "input": {"questions": [{"question": q}]}}]}}).to_string()
        };
        let result = |id: &str| {
            json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "answered"}]}}).to_string()
        };
        std::fs::write(&path, format!("{}\n{}\n", ask("a", "first"), result("a"))).unwrap();
        assert_eq!(open_question(&path), None, "answered");
        std::fs::write(&path, format!("{}\n{}\n{}\n", ask("a", "first"), result("a"), ask("b", "second"))).unwrap();
        let (id, questions) = open_question(&path).unwrap();
        assert_eq!((id.as_str(), questions[0]["question"].as_str()), ("b", Some("second")));
    }
}
