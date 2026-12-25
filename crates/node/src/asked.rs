//! What this node was asked to make, and what came of it, for a day: a start, a fork, a resume or a prompt that is
//! asked for again by the same id is answered as it was, whether the hub asks or somebody at the machine did
//! (ADR-0103, 3). It is kept in the state directory, as a node that was restarted in between would do it twice. No
//! prompt is in it and nothing that a session is lent: ids, and what the answers said.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::node::v2::CommandResult;
use saarthi_proto::prost::{self, Message};

use crate::outbox::now_ms;
use crate::refusal::Refusal;

/// As long as the hub keeps what a client asked for by an id of its own.
const KEPT_MS: i64 = 24 * 60 * 60 * 1000;

/// How much longer one may lie in the file, which is written anew then.
const LEFT_MS: i64 = 60 * 60 * 1000;

/// How many are kept at most, the latest.
const MOST: usize = 5000;

/// One of them, as a line of the file; the last of an id counts.
#[derive(Clone, PartialEq, Message)]
#[prost(prost_path = "prost")]
struct Kept {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(int64, tag = "2")]
    came_ms: i64,
    /// What the session is called everywhere.
    #[prost(string, tag = "3")]
    session: String,
    /// None as long as it is under way.
    #[prost(message, optional, tag = "4")]
    answer: Option<CommandResult>,
    /// It was refused, and nothing was done: asked again it is carried out.
    #[prost(bool, tag = "5")]
    not_done: bool,
}

/// What is known of a command that has just come.
pub(crate) enum Known {
    /// It is to be carried out.
    New,
    /// Its answer is on its way.
    UnderWay,
    Said(Box<CommandResult>),
}

#[derive(Default)]
struct All {
    by_id: HashMap<String, Kept>,
    path: Option<PathBuf>,
    file: Option<File>,
    /// Since when, and how much, the file has.
    since_ms: i64,
    lines: usize,
}

#[derive(Default)]
pub(crate) struct Asked(Mutex<All>);

/// What is said to whoever asks, first or again, and nothing more.
fn told(r: CommandResult) -> CommandResult {
    let CommandResult { ok, error, code, failure, note, queued, fork_in, memory_added, memory_kept, .. } = r;
    CommandResult { ok, error, code, failure, note, queued, fork_in, memory_added, memory_kept, ..Default::default() }
}

/// What may have been done: nobody knows any more.
fn unsure() -> CommandResult {
    let why =
        "it may have been done, as the node was restarted since it was asked for this: look before you ask for it anew";
    Refusal::unsure(why).on(CommandResult::default())
}

impl Asked {
    /// Reads what an earlier run was asked and keeps the rest there too; with no path it is forgotten with this one.
    pub(crate) fn kept_in(path: Option<PathBuf>) -> Self {
        let mut all = All::default();
        if let Some(path) = path {
            let kept = std::fs::read(&path).unwrap_or_else(|e| {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::error!(file = %path.display(), error = %e, "what this node was asked for cannot be read: asked again, it may do it twice");
                }
                Vec::new()
            });
            let mut left = kept.as_slice();
            // The end of one that was stopped in is no line.
            while let Ok(k) = Kept::decode_length_delimited(&mut left)
                .map_err(drop)
                .and_then(|k| if k.id.is_empty() { Err(()) } else { Ok(k) })
            {
                all.by_id.insert(k.id.clone(), k);
            }
            // What was under way ended with the node, or went on without it.
            for k in all.by_id.values_mut().filter(|k| k.answer.is_none() && !k.not_done) {
                k.answer = Some(unsure());
            }
            all.path = Some(path);
            all.write_anew();
        }
        Self(Mutex::new(all))
    }

    /// Takes a command that has just come, for a session called so everywhere; `again` when whoever asks has asked
    /// before.
    pub(crate) fn take(&self, id: &str, session: &str, again: bool) -> Known {
        let mut all = self.0.lock().expect("not poisoned");
        let now = now_ms();
        all.by_id.retain(|_, k| now - k.came_ms < KEPT_MS);
        match all.by_id.get(id) {
            Some(Kept { answer: Some(answer), session, .. }) => {
                return Known::Said(Box::new(named(answer.clone(), id, session)));
            }
            Some(k) if !k.not_done => return Known::UnderWay,
            None if again => return Known::Said(Box::new(named(unsure(), id, session))),
            _ => {}
        }
        all.keep(Kept { id: id.into(), came_ms: now, session: session.into(), ..Default::default() });
        Known::New
    }

    /// Takes in what one of them came to, and says with it which session it was about.
    pub(crate) fn learn(&self, result: CommandResult) -> CommandResult {
        let mut all = self.0.lock().expect("not poisoned");
        let Some(k) = all.by_id.get(&result.command_id).cloned() else { return result };
        let unsure = matches!(result.failure.as_ref().and_then(|f| f.why.as_ref()), Some(Why::Unsure(_)));
        // For a resume that cannot go on here the hub makes a fork, and by the same answer the same one.
        let stands = result.ok || unsure || !result.fork_in.is_empty();
        let answer = told(result);
        let result = named(answer.clone(), &k.id, &k.session);
        all.keep(Kept { answer: stands.then_some(answer), not_done: !stands, ..k });
        result
    }
}

fn named(answer: CommandResult, id: &str, session: &str) -> CommandResult {
    CommandResult { command_id: id.into(), session_id: session.into(), ..answer }
}

impl All {
    fn keep(&mut self, k: Kept) {
        let line = k.encode_length_delimited_to_vec();
        self.by_id.insert(k.id.clone(), k);
        if self.lines >= 2 * MOST || self.by_id.len() > MOST || now_ms() - self.since_ms > KEPT_MS + LEFT_MS {
            return self.write_anew();
        }
        let written = self.file.as_mut().map(|f| f.write_all(&line));
        self.lines += 1;
        if let Some(Err(e)) = written {
            tracing::warn!(error = %e, "what this node was asked for is not kept over a restart");
        }
    }

    /// Writes the file as it is to be: what is of today, and each once.
    fn write_anew(&mut self) {
        let now = now_ms();
        self.by_id.retain(|_, k| now - k.came_ms < KEPT_MS);
        let mut all: Vec<&Kept> = self.by_id.values().collect();
        all.sort_by_key(|k| k.came_ms);
        // Room for some, or the next would have it written again.
        let over = if all.len() > MOST { all.len() - MOST * 9 / 10 } else { 0 };
        let gone: Vec<String> = all.drain(..over).map(|k| k.id.clone()).collect();
        (self.since_ms, self.lines) = (all.first().map_or(now, |k| k.came_ms), all.len());
        let bytes: Vec<u8> = all.iter().flat_map(|k| k.encode_length_delimited_to_vec()).collect();
        gone.iter().for_each(|id| drop(self.by_id.remove(id)));
        let Some(path) = &self.path else { return };
        match put(path, &bytes) {
            Ok(file) => self.file = Some(file),
            Err(e) => {
                tracing::warn!(file = %path.display(), error = %e, "what this node was asked for is not kept over a restart")
            }
        }
    }
}

/// Puts a file of these bytes in the place of the one there, and leaves it open for more.
fn put(path: &Path, bytes: &[u8]) -> std::io::Result<File> {
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut file = OpenOptions::new().append(true).create_new(true).mode(0o600).open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_data()?;
    std::fs::rename(&tmp, path)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(id: &str, ok: bool) -> CommandResult {
        CommandResult { command_id: id.into(), ok, note: "started".into(), ..Default::default() }
    }

    fn said(known: Known) -> CommandResult {
        match known {
            Known::Said(r) => *r,
            Known::New => panic!("new"),
            Known::UnderWay => panic!("under way"),
        }
    }

    #[test]
    fn what_was_asked_is_known_over_a_restart_for_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("asked");
        let open = || Asked::kept_in(Some(path.clone()));
        let asked = open();
        for id in ["done", "refused", "cut"] {
            assert!(matches!(asked.take(id, &format!("s_{id}"), false), Known::New));
        }
        assert!(matches!(asked.take("done", "s_other", true), Known::UnderWay));
        assert_eq!(asked.learn(answer("done", true)).session_id, "s_done");
        asked.learn(answer("refused", false));
        // Something that nobody asks for twice is not its business.
        assert_eq!(asked.learn(answer("a kill", true)), answer("a kill", true));
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&path.metadata().unwrap().permissions()) & 0o777, 0o600);

        // The last line of it was cut.
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend([40, 10, 3]);
        std::fs::write(&path, bytes).unwrap();
        for _ in 0..2 {
            let asked = open();
            // Whoever asks calls the session as it likes: it is told which it is.
            let r = said(asked.take("done", "s_other", false));
            assert_eq!((r.command_id.as_str(), r.session_id.as_str(), r.ok), ("done", "s_done", true));
            let r = said(asked.take("cut", "s_cut", false));
            assert!(!r.ok && matches!(r.failure.unwrap().why, Some(Why::Unsure(_))));
        }
        let asked = open();
        assert!(matches!(asked.take("refused", "s_again", true), Known::New));
        assert!(!said(asked.take("never", "s_never", true)).ok, "it may have been");

        // A day later there is nothing of it.
        asked.0.lock().unwrap().by_id.values_mut().for_each(|k| k.came_ms -= KEPT_MS);
        assert!(matches!(asked.take("done", "s_new", false), Known::New));
        asked.0.lock().unwrap().write_anew();
        assert_eq!(open().0.lock().unwrap().by_id.len(), 1);
    }

    #[test]
    fn only_so_many_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("asked");
        let asked = Asked::kept_in(Some(path.clone()));
        for n in 0..MOST + 10 {
            asked.take(&format!("{n:032}"), "s_000000000000000000000000", false);
            asked.learn(answer(&format!("{n:032}"), true));
        }
        assert!(asked.0.lock().unwrap().by_id.len() <= MOST);
        assert!(path.metadata().unwrap().len() < 2 << 20, "{}", path.metadata().unwrap().len());
        assert!(matches!(asked.take(&format!("{:032}", MOST + 9), "", false), Known::Said(_)));
    }
}
