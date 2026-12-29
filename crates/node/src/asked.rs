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

use saarthi_proto::control::v2::Cursor;
use saarthi_proto::control::v2::failure::Why;
use saarthi_proto::node::v2::{Command, CommandResult, command::Action};
use saarthi_proto::prost::{self, Message};

use sha2::{Digest, Sha256};
use tokio::sync::Notify;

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
    /// Where the session stood before it.
    #[prost(message, optional, tag = "6")]
    place: Option<Cursor>,
    /// What was asked, hashed; none of one that a node of 0.30 kept.
    #[prost(bytes = "vec", tag = "7")]
    what: Vec<u8>,
}

/// What a command asks for, by which the same id with something else is told from the same again. Nothing that the hub
/// adds is in it, as an account's usual model: at a machine's own socket the same is asked without that.
fn what(cmd: &Command) -> Vec<u8> {
    let prompted = |text: &str, how: &str| vec![cmd.session_id.clone(), text.into(), how.into()];
    let parts = match &cmd.action {
        Some(Action::Spawn(s)) => vec![s.cwd.clone(), s.prompt.clone()],
        Some(Action::Fork(f)) => vec![f.cwd.clone(), f.prompt.clone()],
        Some(Action::Resume(r)) => prompted(&r.prompt, "resume"),
        Some(Action::Prompt(p)) => prompted(&p.text, if p.queue { "queued" } else { "" }),
        Some(Action::Interrupt(i)) => prompted(i.then_prompt.as_deref().unwrap_or_default(), "interrupt"),
        _ => Vec::new(),
    };
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    hash.finalize().to_vec()
}

/// What is known of a command that has just come.
pub(crate) enum Known {
    /// It is to be carried out.
    New,
    /// Its answer is on its way.
    UnderWay,
    Said(Box<CommandResult>),
    /// Something else was asked for by this id.
    Another,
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
pub(crate) struct Asked {
    all: Mutex<All>,
    /// One of them came to something.
    learnt: Notify,
}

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
        Self { all: Mutex::new(all), learnt: Notify::new() }
    }

    /// Takes a command that has just come, its session called as everywhere, which stands at `place`; `again` in it when
    /// whoever asks has asked before.
    pub(crate) fn take(&self, cmd: &Command, place: Cursor) -> Known {
        let Command { id, session_id: session, again, .. } = cmd;
        let (what, again) = (what(cmd), *again);
        let mut all = self.all.lock().expect("not poisoned");
        let now = now_ms();
        all.by_id.retain(|_, k| now - k.came_ms < KEPT_MS);
        match all.by_id.get(id) {
            Some(k) if !k.not_done && !k.what.is_empty() && k.what != what => return Known::Another,
            Some(Kept { answer: Some(answer), session, .. }) => {
                return Known::Said(Box::new(named(answer.clone(), id, session)));
            }
            Some(k) if !k.not_done => return Known::UnderWay,
            None if again => return Known::Said(Box::new(named(unsure(), id, session))),
            _ => {}
        }
        let (id, session) = (id.clone(), session.clone());
        all.keep(Kept { id, came_ms: now, session, place: Some(place), what, ..Default::default() });
        Known::New
    }

    /// Where the session stood before a command, as it was when that first came; none for one that is not known.
    pub(crate) fn place(&self, id: &str) -> Option<Cursor> {
        self.all.lock().expect("not poisoned").by_id.get(id)?.place.clone()
    }

    /// It stands elsewhere after all: a prompt that was queued unasked is waited for from after what runs.
    pub(crate) fn moves(&self, id: &str, place: Cursor) {
        if let Some(kept) = self.all.lock().expect("not poisoned").by_id.get_mut(id) {
            kept.place = Some(place);
        }
    }

    /// Whether a command was asked for already, and may have been done.
    pub(crate) fn knows(&self, id: &str) -> bool {
        self.all.lock().expect("not poisoned").by_id.get(id).is_some_and(|k| !k.not_done)
    }

    /// What the session is called that a command is about.
    pub(crate) fn session(&self, id: &str) -> Option<String> {
        self.all.lock().expect("not poisoned").by_id.get(id).map(|k| k.session.clone())
    }

    /// What a command under way comes to.
    pub(crate) async fn over(&self, id: &str) -> CommandResult {
        loop {
            let learnt = self.learnt.notified();
            tokio::pin!(learnt);
            learnt.as_mut().enable();
            {
                let all = self.all.lock().expect("not poisoned");
                match all.by_id.get(id) {
                    Some(k) if k.answer.is_none() && !k.not_done => {}
                    Some(k) if k.answer.is_some() => {
                        return named(k.answer.clone().expect("just seen"), id, &k.session);
                    }
                    // Refused, which only the one that was refused was told the words of.
                    _ => {
                        let why = "it was refused when it was asked for at the same moment: ask for it again";
                        return named(Refusal::later(why).on(CommandResult::default()), id, "");
                    }
                }
            }
            learnt.await;
        }
    }

    /// Takes in what one of them came to, and says with it which session it was about.
    pub(crate) fn learn(&self, result: CommandResult) -> CommandResult {
        let mut all = self.all.lock().expect("not poisoned");
        let Some(k) = all.by_id.get(&result.command_id).cloned() else { return result };
        let unsure = matches!(result.failure.as_ref().and_then(|f| f.why.as_ref()), Some(Why::Unsure(_)));
        // For a resume that cannot go on here the hub makes a fork, and by the same answer the same one.
        let stands = result.ok || unsure || !result.fork_in.is_empty();
        let answer = told(result);
        let result = named(answer.clone(), &k.id, &k.session);
        all.keep(Kept { answer: stands.then_some(answer), not_done: !stands, ..k });
        self.learnt.notify_waiters();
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
    use saarthi_proto::node::v2::{Prompt, Spawn};

    use super::*;

    fn answer(id: &str, ok: bool) -> CommandResult {
        CommandResult { command_id: id.into(), ok, note: "started".into(), ..Default::default() }
    }

    fn take(asked: &Asked, id: &str, session: &str, again: bool) -> Known {
        let spawn = Some(Action::Spawn(Spawn { prompt: "go".into(), ..Default::default() }));
        let (id, session_id) = (id.into(), session.into());
        asked.take(&Command { id, session_id, again, action: spawn, ..Default::default() }, Cursor::default())
    }

    fn said(known: Known) -> CommandResult {
        match known {
            Known::Said(r) => *r,
            Known::New => panic!("new"),
            Known::UnderWay => panic!("under way"),
            Known::Another => panic!("another"),
        }
    }

    #[test]
    fn what_was_asked_is_known_over_a_restart_for_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("asked");
        let open = || Asked::kept_in(Some(path.clone()));
        let asked = open();
        for id in ["done", "refused", "cut"] {
            assert!(matches!(take(&asked, id, &format!("s_{id}"), false), Known::New));
        }
        assert!(matches!(take(&asked, "done", "s_other", true), Known::UnderWay));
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
            let r = said(take(&asked, "done", "s_other", false));
            assert_eq!((r.command_id.as_str(), r.session_id.as_str(), r.ok), ("done", "s_done", true));
            let r = said(take(&asked, "cut", "s_cut", false));
            assert!(!r.ok && matches!(r.failure.unwrap().why, Some(Why::Unsure(_))));
        }
        let asked = open();
        assert!(matches!(take(&asked, "refused", "s_again", true), Known::New));
        assert!(!said(take(&asked, "never", "s_never", true)).ok, "it may have been");

        // A day later there is nothing of it.
        asked.all.lock().unwrap().by_id.values_mut().for_each(|k| k.came_ms -= KEPT_MS);
        assert!(matches!(take(&asked, "done", "s_new", false), Known::New));
        asked.all.lock().unwrap().write_anew();
        assert_eq!(open().all.lock().unwrap().by_id.len(), 1);
    }

    #[test]
    fn only_so_many_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("asked");
        let asked = Asked::kept_in(Some(path.clone()));
        for n in 0..MOST + 10 {
            take(&asked, &format!("{n:032}"), "s_000000000000000000000000", false);
            asked.learn(answer(&format!("{n:032}"), true));
        }
        assert!(asked.all.lock().unwrap().by_id.len() <= MOST);
        assert!(path.metadata().unwrap().len() < 2 << 20, "{}", path.metadata().unwrap().len());
        assert!(matches!(take(&asked, &format!("{:032}", MOST + 9), "", false), Known::Said(_)));
    }

    /// The hub asks and somebody at the machine asks, by one id: it is the same or it is refused, whoever was first.
    #[tokio::test]
    async fn an_id_is_good_for_what_it_was_given_for_and_whoever_asks_for_that_hears_of_it() {
        let asked = Asked::default();
        let prompt = |session: &str, text: &str| {
            let action = Some(Action::Prompt(Prompt { text: text.into(), ..Default::default() }));
            Command { id: "r".into(), session_id: session.into(), action, ..Default::default() }
        };
        let place = |turn: &str| Cursor { turn: turn.into(), ..Default::default() };
        assert!(matches!(asked.take(&prompt("s", "go"), place("one")), Known::New));
        for other in [prompt("s", "stop"), prompt("t", "go")] {
            assert!(matches!(asked.take(&other, place("two")), Known::Another));
        }
        assert!(matches!(asked.take(&prompt("s", "go"), place("two")), Known::UnderWay));
        let (over, _) = tokio::join!(asked.over("r"), async { asked.learn(answer("r", true)) });
        assert!(over.ok && over.session_id == "s");
        assert!(asked.over("r").await.ok);
        // Where it stood when that was first asked, though it stands elsewhere now.
        assert_eq!(asked.place("r"), Some(place("one")));
        // What was refused was not done, and its id is as new.
        let refused = Command { id: "q".into(), ..prompt("s", "go") };
        assert!(matches!(asked.take(&refused, place("")), Known::New));
        asked.learn(answer("q", false));
        assert!(matches!(asked.take(&Command { id: "q".into(), ..prompt("s", "stop") }, place("")), Known::New));
    }
}
