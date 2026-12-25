//! Tails the records a harness writes of a session, its subagents' beside them, and turns them into
//! facts ([`Records::facts`]). The lines a conversation is continued from go to the hub, so its copy can
//! rebuild a transcript a node no longer has; the rest are state. The tailer is also where a session's
//! turns are made ([`Turns`]): what the hooks, the registry and the stream say of them is told to it, so
//! that it falls in order with the lines it may outrun.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::fact::{Body, Fact, Mark, TaskNews, Turn};
use saarthi_harness::turns::Turns;
use saarthi_harness::{Harness, ParseState, Records, wire};
use saarthi_proto::event::v1::Session;
use saarthi_proto::event::v2::{Record, RecordKind, State, Title, fact::Body as Said};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::{mpsc, watch};

use crate::outbox::{Outbox, now_ms};

/// One file being followed: how far it has been read, the last bytes before that, and any partial last line.
#[derive(Default)]
struct Follow {
    offset: u64,
    last: Vec<u8>,
    partial: Vec<u8>,
}

/// How far a session's transcripts have been read, kept across a stop so that a resumed
/// session continues where it left off instead of replaying its history.
pub struct TailState {
    harness: Arc<dyn Harness>,
    files: HashMap<PathBuf, Follow>,
    meta: Meta,
    parse: ParseState,
    turns: Turns,
    /// When it was first followed: what was said of turns before then, an earlier run of the node has
    /// said already.
    since: i64,
    /// Since when it has run. Of a turn from between the two only lines the hub does not have tell news,
    /// as those written while the node was away; from before, they are a fork's copies.
    began: i64,
    /// The last record of the session's own thread that was read, where a turn that ends now ends.
    last: String,
    /// The agents whose file beside the lines was read.
    agents: HashSet<String>,
}

impl TailState {
    pub fn new(harness: Arc<dyn Harness>, began: i64) -> Self {
        Self {
            harness,
            files: HashMap::new(),
            meta: Meta::default(),
            parse: ParseState::default(),
            turns: Turns::default(),
            since: now_ms(),
            began,
            last: String::new(),
            agents: HashSet::new(),
        }
    }

    /// The node drives the session from `now` on.
    pub fn drive(&mut self, now: i64) {
        self.turns.drive(now);
    }

    /// It is at a terminal from here on.
    pub fn at_a_terminal(&mut self) {
        self.turns.at_a_terminal();
    }
}

/// What a hook, the registry or the stream says that concerns a session's turns.
#[derive(Debug)]
pub struct Told {
    pub facts: Vec<Body>,
    pub read: Read,
}

/// When the lines are read that go with what is told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Read {
    /// At once, and first: a stream says a turn's end when all of its lines are written.
    Before,
    /// At once, but after: a hook says it while the last are still to come.
    After,
    /// At the next poll.
    Later,
}

/// What a session is about and where, from its main transcript: its titles by where they came
/// from and its git branch, sent as its state when the best of them changes (phase
/// PHS-20261117-f22kxe item 3). A title cleared falls back to the next.
///
/// A resumed or forked session's transcript starts with the lines of the session it came
/// from, under that session's id: the last such id before its own lines is its parent (phase
/// PHS-20261117-f22kxe item 15).
#[derive(Default)]
struct Meta {
    /// By rank, the best first: where it came from and its text.
    titles: BTreeMap<usize, (&'static str, String)>,
    branch: String,
    parent: String,
    /// The uuid of its first message line, and whether a fork's origin was looked for by it.
    first_uuid: String,
    looked: bool,
    sent: Option<(String, &'static str, String, String)>,
}

impl Meta {
    fn take(&mut self, fact: Body) {
        match fact {
            Body::Title { rank, source, text } => {
                self.titles.insert(rank, (source, text));
            }
            Body::Branch(b) => self.branch = b,
            Body::Parent(p) => self.parent = p,
            _ => {}
        }
    }

    /// The best title, its source, and the branch, when they differ from what was sent.
    fn changed(&mut self) -> Option<State> {
        let best = self.titles.values().find(|(_, t)| !t.is_empty());
        let (source, title) = best.cloned().unwrap_or_default();
        let now = (title, source, self.branch.clone(), self.parent.clone());
        if self.sent.as_ref() == Some(&now) || (now.0.is_empty() && now.2.is_empty() && now.3.is_empty()) {
            return None;
        }
        let state = State {
            title: Some(Title { text: now.0.clone(), source: now.1.into() }),
            branch: Some(now.2.clone()),
            parent: Some(now.3.clone()).filter(|p| !p.is_empty()),
            ..Default::default()
        };
        self.sent = Some(now);
        Some(state)
    }
}

/// Whether a raw line is the record `id`, parsed only when it has the id in it at all.
pub fn is_record(records: &dyn Records, raw: &str, id: &str) -> bool {
    raw.contains(id) && records.read(raw, true).is_some_and(|r| r.id == id)
}

/// The session a transcript is of, as far as that says, for one the node knows no more of: it ended. How it
/// was started is not said, and a hub that knows the session takes none of this.
pub fn session_of(harness: &dyn Harness, path: &Path) -> Option<Session> {
    use std::io::BufRead;
    let records = harness.records()?;
    let meta = std::fs::metadata(path).ok()?;
    let ended_ms = crate::disk::written_ms(path)?;
    let id = path.file_stem()?.to_str()?.to_string();
    let lines = std::io::BufReader::new(std::fs::File::open(path).ok()?).lines();
    let cwd = lines.take(200).map_while(Result::ok).find_map(|raw| records.cwd(&raw))?;
    Some(Session {
        harness_session: id.clone(),
        id,
        harness: harness.id().into(),
        cwd,
        transcript_path: path.to_string_lossy().into_owned(),
        started_ms: meta.created().ok().and_then(crate::disk::ms).unwrap_or(ended_ms).min(ended_ms),
        ended_ms: Some(ended_ms),
        from_records: true,
        caps: Some(wire::caps(&harness.caps(saarthi_harness::Origin::Bare))),
        ..Default::default()
    })
}

/// The transcripts among `files` of which the hub does not have all it is to have, those of a session's
/// subagents taken with its own. `files` says how far it has each; one that goes on with nothing for it is told
/// to `whole`, with where it ends.
pub fn owed(records: &dyn Records, files: &HashMap<PathBuf, u64>, whole: impl Fn(&Path, u64)) -> BTreeSet<PathBuf> {
    // A subagent's is in the directory beside its session's.
    let main = |file: &PathBuf| {
        let mut of = file.ancestors().skip(1).map(|dir| dir.with_extension("jsonl"));
        of.find(|f| records.beside(f).as_deref() == file.parent()).unwrap_or_else(|| file.clone())
    };
    let mains: BTreeSet<PathBuf> = files.keys().map(main).filter(|f| f.exists()).collect();
    let lacks = |path: &Path, main: bool| {
        let has = files.get(path).copied().unwrap_or(0);
        let kept = |raw: &[u8]| records.read(&String::from_utf8_lossy(raw), main).is_some_and(|r| r.kept);
        match first_after(path, has, kept) {
            Ok(Ok(())) => true,
            Ok(Err(end)) => {
                if end > has {
                    whole(path, end);
                }
                false
            }
            Err(_) => false,
        }
    };
    let beside = |file: &Path| {
        let dir = records.beside(file).and_then(|dir| std::fs::read_dir(dir).ok());
        dir.into_iter().flatten().flatten().map(|e| e.path())
    };
    // An agent's lines, or the small file about it.
    let of_agent = |path: PathBuf| match records.agent_of(&path) {
        Some(_) => files.get(&path).is_none_or(|has| *has == 0),
        None => path.extension().is_some_and(|e| e == "jsonl") && lacks(&path, false),
    };
    mains.into_iter().filter(|f| lacks(f, true) || beside(f).any(of_agent)).collect()
}

/// Whether a complete line past `from` is one of `these`, else where the last one ends. A file shorter than that
/// was replaced, and all of it is new.
fn first_after(path: &Path, from: u64, these: impl Fn(&[u8]) -> bool) -> std::io::Result<Result<(), u64>> {
    use std::io::{BufRead, Seek};
    let mut file = std::fs::File::open(path)?;
    if file.metadata()?.len() < from {
        return Ok(Ok(()));
    }
    file.seek(SeekFrom::Start(from))?;
    let (mut lines, mut line, mut end) = (std::io::BufReader::new(file), Vec::new(), from);
    while lines.read_until(b'\n', &mut line)? > 0 && line.ends_with(b"\n") {
        if these(&line) {
            return Ok(Ok(()));
        }
        end += line.len() as u64;
        line.clear();
    }
    Ok(Err(end))
}

/// The uuid of the last line of the transcript at `path` that the hub is sent, empty when it
/// has none. Read from the end, as a transcript runs to hundreds of megabytes.
pub fn last_kept(records: &dyn Records, path: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut take = 1 << 20;
    loop {
        let from = size.saturating_sub(take);
        file.seek(SeekFrom::Start(from))?;
        let mut end = Vec::new();
        file.by_ref().take(size - from).read_to_end(&mut end)?;
        // A line cut at either end does not parse, and is passed over.
        for raw in end.split(|b| *b == b'\n').rev() {
            if let Some(r) = records.read(&String::from_utf8_lossy(raw), true).filter(|r| r.kept) {
                return Ok(r.id);
            }
        }
        if from == 0 {
            return Ok(String::new());
        }
        take *= 4;
    }
}

/// When each transcript was made and its first message, neither of which changes, once they were read. A
/// session is compared with every other of its project, and hundreds of them may be read in a row.
static FIRSTS: std::sync::Mutex<BTreeMap<PathBuf, (std::time::SystemTime, String)>> =
    std::sync::Mutex::new(BTreeMap::new());

/// When the transcript at `path` was made, and its first message's id.
fn first_of(records: &dyn Records, path: &Path) -> Option<(std::time::SystemTime, String)> {
    use std::io::BufRead;
    if let Some(known) = FIRSTS.lock().unwrap().get(path) {
        return Some(known.clone());
    }
    let file = std::fs::File::open(path).ok()?;
    let made = file.metadata().and_then(|m| m.created().or_else(|_| m.modified())).ok()?;
    // Within the bookkeeping lines a transcript starts with.
    let mut lines = std::io::BufReader::new(file).lines().take(50).map_while(Result::ok);
    let first = lines.find_map(|line| Some(records.read(&line, true).filter(|r| r.kept && r.spoken)?.id))?;
    FIRSTS.lock().unwrap().insert(path.to_path_buf(), (made, first.clone()));
    Some((made, first))
}

/// The session a fork came from. `--fork-session` copies the parent's lines under the new
/// id, so they do not name it, but they keep their ids: the fork's first message is the
/// parent's. Of the transcripts beside it made before it, the earliest that starts with
/// the same message is its origin; only each file's first lines are read.
fn fork_origin(records: &dyn Records, transcript: &Path) -> Option<String> {
    let (own, first) = first_of(records, transcript)?;
    let beside = std::fs::read_dir(transcript.parent()?).ok()?.flatten().map(|e| e.path());
    let others = beside.filter(|p| p != transcript && p.extension() == transcript.extension());
    let alike =
        others.filter_map(|p| Some((first_of(records, &p).filter(|(made, id)| *made < own && *id == first)?.0, p)));
    alike.min().and_then(|(_, p)| Some(p.file_stem()?.to_str()?.to_string()))
}

/// Follows a session's transcripts until `stop` says when it ended, then reads once more, says that this
/// was the last, and returns its state. A fresh state starts at the beginning of each file, so a session that predates
/// the node is backfilled. What other sources say of its turns comes in over `told`; what the lines
/// say of its background shells goes to `tasks`.
#[allow(clippy::too_many_arguments)]
pub async fn tail(
    session_id: String,
    transcript: PathBuf,
    outbox: Outbox,
    poll: Duration,
    mut stop: watch::Receiver<Option<i64>>,
    mut told: mpsc::UnboundedReceiver<Told>,
    mut state: TailState,
    tasks: mpsc::UnboundedSender<(String, TaskNews)>,
) -> TailState {
    state.parse.own.clone_from(&session_id);
    let mut t = Tailer { session_id, transcript, outbox, state, tasks };
    let mut next_read = tokio::time::Instant::now();
    loop {
        let ended = *stop.borrow();
        if ended.is_some() || next_read <= tokio::time::Instant::now() {
            t.read().await;
            t.outbox.release(&t.session_id).await;
            next_read = tokio::time::Instant::now() + poll;
        }
        let over = t.state.turns.tick(now_ms());
        t.turns(over, true).await;
        if ended.is_some() {
            while let Ok(what) = told.try_recv() {
                t.told(what).await;
            }
            t.see(&Body::Mark(Mark::Gone), now_ms()).await;
            let over = State { ended_ms: ended, ..Default::default() };
            t.outbox.said(&t.session_id, vec![wire::fact(Said::State(over))]).await;
            return t.state;
        }
        let due = t.state.turns.due().map(|due| Duration::from_millis((due - now_ms()).max(0) as u64));
        let wake = due.map_or(next_read, |due| next_read.min(tokio::time::Instant::now() + due));
        tokio::select! {
            _ = tokio::time::sleep_until(wake) => {}
            _ = stop.changed() => {}
            Some(what) = told.recv() => t.told(what).await,
        }
    }
}

struct Tailer {
    session_id: String,
    transcript: PathBuf,
    outbox: Outbox,
    state: TailState,
    tasks: mpsc::UnboundedSender<(String, TaskNews)>,
}

impl Tailer {
    async fn told(&mut self, told: Told) {
        if told.read == Read::Before {
            self.read().await;
        }
        for fact in &told.facts {
            if let Body::Before { call, text } = fact {
                if let Some(Fact { body: Body::Before { call, text }, .. }) =
                    self.state.parse.before(call, text.clone())
                {
                    self.before(call, text, now_ms()).await;
                }
                continue;
            }
            self.see(fact, now_ms()).await;
        }
        if told.read == Read::After {
            self.read().await;
        }
    }

    /// Takes a fact for the turns, said at `at`.
    async fn see(&mut self, fact: &Body, at: i64) {
        let said = self.state.turns.see(fact, at, now_ms());
        self.turns(said, true).await;
    }

    /// Says what a turn came to: where it began, and its end after the last of its own lines. `news` when
    /// a source other than the lines says it, or a line the hub has not seen.
    async fn turns(&self, said: Vec<Turn>, news: bool) {
        for t in said {
            if t.at_ms >= if news { self.state.began.min(self.state.since) } else { self.state.since } {
                let turn = wire::turn(&t, &self.state.last);
                self.outbox.said_at(&self.session_id, vec![wire::fact(Said::Turn(turn))], t.at_ms).await;
            }
        }
    }

    /// Keeps a file as it was before a call at `time_ms`, which the call's line lacks.
    async fn before(&self, call: String, text: String, time_ms: i64) {
        let record = Record { kind: RecordKind::Before.into(), id: call, body: text.into() };
        self.outbox.record(&self.session_id, record, Vec::new(), time_ms, None).await;
    }

    /// Sends what a harness keeps of an agent beside its lines, once: unlike a line it is whole or not there, and
    /// says the same when it is written again.
    async fn agent(&mut self, records: &dyn Records, id: String, path: &Path) {
        let Ok(said) = tokio::fs::read_to_string(path).await else { return };
        // Not whole yet.
        let Some(fact) = records.agent(&id, &said) else { return };
        self.state.agents.insert(id.clone());
        if self.outbox.acked_to(path) > 0 {
            return;
        }
        let end = said.len() as u64;
        let record = Record { kind: RecordKind::Agent.into(), id, body: said.into() };
        let facts = wire::of_agent(&fact).into_iter().collect();
        // As old as the file is: what the hub thinned it does not take again.
        let time_ms = crate::disk::written_ms(path).unwrap_or_else(now_ms);
        self.outbox.record(&self.session_id, record, facts, time_ms, Some((path, end))).await;
    }

    /// Reads what was written since the last time.
    async fn read(&mut self) {
        let harness = self.state.harness.clone();
        let Some(records) = harness.records() else { return };
        let mut paths = vec![self.transcript.clone()];
        if let Some(beside) = records.beside(&self.transcript)
            && let Ok(mut dir) = tokio::fs::read_dir(beside).await
        {
            while let Ok(Some(entry)) = dir.next_entry().await {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "jsonl") {
                    paths.push(path);
                } else if let Some(id) = records.agent_of(&path).filter(|id| !self.state.agents.contains(id)) {
                    self.agent(records, id, &path).await;
                }
            }
        }
        for path in paths {
            let follow = self.state.files.entry(path.clone()).or_default();
            let main = path == self.transcript;
            // What the hub already has of this file is read, for its title and its turns, and not
            // sent again (item 20); a file shorter than that was replaced, and goes whole.
            if follow.offset == 0 {
                self.outbox.follows(&path);
                let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
                if len < self.outbox.acked_to(&path) {
                    self.outbox.forget(&path);
                }
            }
            let mut has = self.outbox.acked_to(&path);
            loop {
                let follow = self.state.files.get_mut(&path).expect("put there above");
                let Some((lines, more)) = read_new_lines(&path, follow).await else {
                    tracing::warn!(file = %path.display(), "a transcript was rewritten: it is read and sent from its start");
                    self.outbox.forget(&path);
                    (*follow, has) = (Follow::default(), 0);
                    continue;
                };
                for (raw, end) in lines {
                    self.line(records, &raw, main, (&path, end), end <= has).await;
                }
                if !more {
                    break;
                }
            }
            if let Some(f) = self.state.files.get(&path) {
                self.outbox.read_to(&path, f.offset - f.partial.len() as u64);
            }
        }
        self.about().await;
    }

    /// Reads one line, which ends at `at`; `known` when the hub has it.
    async fn line(&mut self, records: &dyn Records, raw: &str, main: bool, at: (&Path, u64), known: bool) {
        let Some(record) = records.read(raw, main) else { return };
        let facts = records.facts(&record, &mut self.state.parse);
        let now = now_ms();
        let time_ms = facts.first().and_then(|f| f.time_ms).unwrap_or(now);
        // A prompt can end the turn before it, and that is said before its line is; what else a line says
        // of its turn, after.
        let (first, after): (Vec<Fact>, Vec<Fact>) =
            facts.iter().cloned().partition(|f| matches!(f.body, Body::Mark(Mark::Prompt { .. })));
        for fact in first {
            self.mark(fact, !known).await;
        }
        if record.kept {
            if !known {
                let (kept, said) = (line_record(&record), wire::of_record(&record, &facts));
                self.outbox.record(&self.session_id, kept, said, time_ms, Some(at)).await;
            }
            if main {
                self.state.last.clone_from(&record.id);
                if self.state.meta.first_uuid.is_empty() && record.spoken {
                    self.state.meta.first_uuid.clone_from(&record.id);
                }
            }
        }
        for fact in after {
            match fact.body {
                Body::Title { .. } | Body::Branch(_) | Body::Parent(_) => self.state.meta.take(fact.body),
                Body::Task(news) => {
                    let _ = self.tasks.send((self.session_id.clone(), news));
                }
                Body::Before { call, text } if !known => self.before(call, text, time_ms).await,
                Body::Mark(_) => self.mark(fact, !known).await,
                _ => {}
            }
        }
    }

    async fn mark(&mut self, fact: Fact, news: bool) {
        let (Body::Mark(mark), now) = (&fact.body, now_ms()) else { return };
        let said = self.state.turns.read(mark, fact.time_ms.unwrap_or(now), now);
        self.turns(said, news).await;
    }

    /// Says what the session is about when that changed.
    async fn about(&mut self) {
        let meta = &mut self.state.meta;
        // A fork's origin, looked for once its first message is in, if its lines named none.
        if !meta.looked && !meta.first_uuid.is_empty() {
            meta.looked = true;
            let harness = self.state.harness.clone();
            if meta.parent.is_empty() {
                let path = self.transcript.clone();
                let origin = tokio::task::spawn_blocking(move || fork_origin(harness.records()?, &path)).await;
                meta.parent = origin.ok().flatten().unwrap_or_default();
            }
        }
        // The hub keeps of it what is new.
        if let Some(state) = meta.changed() {
            self.outbox.said(&self.session_id, vec![wire::fact(Said::State(state))]).await;
        }
    }
}

/// A line as the hub keeps it.
pub fn line_record(r: &saarthi_harness::Record) -> Record {
    Record { kind: RecordKind::Line.into(), id: r.id.clone(), body: r.raw.into() }
}

/// How much of a file is read at a time: a transcript runs to hundreds of megabytes.
const READ_MAX: u64 = 4 << 20;

/// How many of the bytes read last are kept, to tell whether a file still has them there: with a line's id or its
/// time in them no two are alike.
const LAST: usize = 512;

/// Complete lines appended since the last read, each with where it ends in the file, and whether there is
/// more to read. `None` when the file is not what was read of it with more behind it: Claude Code only appends,
/// but can take a line out ([[EXP-20261225-aahh6q]]), and a person can put another file in its place.
async fn read_new_lines(path: &Path, follow: &mut Follow) -> Option<(Vec<(String, u64)>, bool)> {
    let nothing = || Some((Vec::new(), false));
    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return nothing();
    };
    let len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    if len < follow.offset {
        return None;
    }
    let mut last = vec![0; follow.last.len()];
    let from = SeekFrom::Start(follow.offset - last.len() as u64);
    if len == follow.offset || file.seek(from).await.is_err() || file.read_exact(&mut last).await.is_err() {
        return nothing();
    }
    if last != follow.last {
        return None;
    }
    // where the held partial line starts in the file
    let (start, had) = (follow.offset - follow.partial.len() as u64, follow.partial.len());
    let read = file.take(READ_MAX).read_to_end(&mut follow.partial).await;
    follow.offset = start + follow.partial.len() as u64;
    last.extend(&follow.partial[had.max(follow.partial.len().saturating_sub(LAST))..]);
    follow.last = last.split_off(last.len().saturating_sub(LAST));
    let more = read.is_ok_and(|n| n > 0) && follow.offset < len;
    // Only complete lines are decoded, so a character split across two reads stays whole.
    let Some(end) = follow.partial.iter().rposition(|&b| b == b'\n') else {
        return Some((Vec::new(), more));
    };
    let complete: Vec<u8> = follow.partial.drain(..=end).collect();
    follow.partial.shrink_to_fit();
    let mut out = Vec::new();
    let mut from = 0;
    for (i, _) in complete.iter().enumerate().filter(|(_, b)| **b == b'\n') {
        let line = String::from_utf8_lossy(&complete[from..i]);
        let line = line.trim_end_matches('\r');
        if !line.trim().is_empty() {
            out.push((line.to_string(), start + i as u64 + 1));
        }
        from = i + 1;
    }
    Some((out, more))
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_harness::claude::Claude;

    fn assistant(msg_id: &str, block: &str) -> String {
        serde_json::json!({
            "type": "assistant", "uuid": format!("u-{msg_id}-{block}"), "sessionId": "s1",
            "message": {
                "id": msg_id, "model": "claude-opus-5-5", "role": "assistant",
                "content": [{"type": block}],
                "usage": {"input_tokens": 4, "output_tokens": 280,
                          "cache_read_input_tokens": 35321, "cache_creation_input_tokens": 20779}
            }
        })
        .to_string()
    }

    /// What a session is about, from raw lines of the session `own`.
    struct About(Meta, ParseState);

    impl About {
        fn of(own: &str) -> Self {
            let mut state = ParseState::default();
            state.own = own.into();
            Self(Meta::default(), state)
        }

        fn observe(&mut self, raw: &str) {
            let facts = Claude.facts(&Claude.read(raw, true).unwrap(), &mut self.1);
            facts.into_iter().for_each(|f| self.0.take(f.body));
        }

        /// Its title, where that came from, its branch and its parent.
        fn changed(&mut self) -> Option<(String, String, String, String)> {
            let s = self.0.changed()?;
            let title = s.title.unwrap();
            Some((title.text, title.source, s.branch.unwrap(), s.parent.unwrap_or_default()))
        }
    }

    #[test]
    fn a_session_is_titled_by_its_best_source_and_named_over_generated() {
        let mut m = About::of("");
        assert_eq!(m.changed(), None, "nothing known yet");
        m.observe(r#"{"type":"user","uuid":"a","gitBranch":"main","message":{"content":"hi"}}"#);
        m.observe(r#"{"type":"ai-title","aiTitle":"Fix the parser","sessionId":"s"}"#);
        let v = m.changed().unwrap();
        assert_eq!((v.0.as_str(), v.1.as_str(), v.2.as_str()), ("Fix the parser", "ai-title", "main"));
        m.observe(r#"{"type":"ai-title","aiTitle":"Fix the parser","sessionId":"s"}"#);
        assert_eq!(m.changed(), None, "the same again sends nothing");
        m.observe(r#"{"type":"agent-name","agentName":"Parser rework","sessionId":"s"}"#);
        let v = m.changed().unwrap();
        assert_eq!((v.0.as_str(), v.1.as_str()), ("Parser rework", "name"));
        // A name cleared falls back to the generated title (after the parent, below).
        m.observe(r#"{"type":"agent-name","agentName":"","sessionId":"s"}"#);
        assert_eq!(m.changed().unwrap().0, "Fix the parser");
    }

    #[test]
    fn the_last_line_the_hub_is_sent_is_found_from_the_end() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let kept = |uuid: &str, pad: usize| {
            format!("{{\"type\":\"user\",\"uuid\":\"{uuid}\",\"é\":\"{}\"}}\n", "x".repeat(pad))
        };
        let with = |text: String| {
            std::fs::write(file.path(), text).unwrap();
            last_kept(&Claude, file.path()).unwrap()
        };
        // claude's own state lines and one still being written are passed over
        let tail = "{\"type\":\"last-prompt\"}\n{\"type\":\"other\",\"uuid\":\"z\"}\n{\"type\":\"user\",\"uu";
        assert_eq!(with(kept("a", 0) + &kept("b", 0) + tail), "b");
        // a last line longer than what is read at first
        assert_eq!(with(kept("a", 0) + &kept("b", 3 << 20) + tail), "b");
        assert_eq!(with(tail.into()), "");
    }

    #[test]
    fn a_fork_is_traced_to_the_earliest_transcript_that_starts_like_it() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, first: &str| {
            let body = format!(
                "{{\"type\":\"mode\",\"sessionId\":\"{name}\"}}\n{{\"type\":\"user\",\"uuid\":\"{first}\",\"sessionId\":\"{name}\"}}\n"
            );
            std::fs::write(dir.path().join(format!("{name}.jsonl")), body).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        write("original", "m1");
        write("unrelated", "m9");
        write("fork", "m1");
        write("later", "m1");
        let fork = dir.path().join("fork.jsonl");
        assert_eq!(fork_origin(&Claude, &fork).as_deref(), Some("original"));
        // The original has none: what starts like it came after it.
        assert_eq!(fork_origin(&Claude, &dir.path().join("original.jsonl")), None);
        assert_eq!(fork_origin(&Claude, &dir.path().join("unrelated.jsonl")), None);
        // Each was opened once: every session of a project asks this of all the others.
        use std::os::unix::fs::PermissionsExt;
        for f in std::fs::read_dir(dir.path()).unwrap().flatten() {
            std::fs::set_permissions(f.path(), std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        assert_eq!(fork_origin(&Claude, &fork).as_deref(), Some("original"));
    }

    #[test]
    fn a_resumed_session_names_the_session_it_continues() {
        let mut m = About::of("child");
        // A chain: the grandparent's lines, then the parent's, then its own.
        m.observe(r#"{"type":"user","uuid":"a","sessionId":"grandparent","message":{"content":"one"}}"#);
        m.observe(r#"{"type":"user","uuid":"b","sessionId":"parent","message":{"content":"two"}}"#);
        m.observe(r#"{"type":"user","uuid":"c","sessionId":"child","message":{"content":"three"}}"#);
        // A line of another session after its own (a subagent's, say) changes nothing.
        m.observe(r#"{"type":"user","uuid":"d","sessionId":"other","message":{"content":"four"}}"#);
        assert_eq!(m.changed().unwrap().3, "parent");
        let mut fresh = About::of("s");
        fresh.observe(r#"{"type":"user","uuid":"a","sessionId":"s","gitBranch":"main","message":{"content":"hi"}}"#);
        assert_eq!(fresh.changed().unwrap().3, "");
    }

    #[tokio::test]
    async fn tails_main_and_subagent_files_across_partial_writes() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let transcript = dir.path().join("s1.jsonl");
        let sub = dir.path().join("s1/subagents");
        std::fs::create_dir_all(&sub).unwrap();
        let mut main = std::fs::File::create(&transcript).unwrap();
        let line = assistant("msg_1", "text");
        // Half a line first: nothing is emitted until the newline lands.
        write!(main, "{}", &line[..20]).unwrap();

        let (outbox, mut rx) = Outbox::new(64);
        let (stop_tx, stop_rx) = watch::channel(None);
        let task = tokio::spawn(tail(
            "s1".into(),
            transcript.clone(),
            outbox,
            Duration::from_millis(20),
            stop_rx,
            mpsc::unbounded_channel().1,
            TailState::new(Arc::new(Claude), now_ms()),
            tokio::sync::mpsc::unbounded_channel().0,
        ));
        tokio::time::sleep(Duration::from_millis(60)).await;
        writeln!(main, "{}", &line[20..]).unwrap();
        std::fs::write(sub.join("agent-x.jsonl"), assistant("msg_2", "text") + "\n").unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        stop_tx.send(Some(1)).unwrap();
        task.await.unwrap();

        let lines = lines_sent(&mut rx);
        assert_eq!(lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["u-msg_1-text", "u-msg_2-text"]);
    }

    /// What claude keeps of an agent beside its lines goes to the hub once it is whole, and once.
    #[tokio::test]
    async fn the_file_of_an_agent_is_sent_once_and_whole() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("s1/subagents");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.path().join("s1.jsonl"), "").unwrap();
        let about = sub.join("agent-a1.meta.json");
        std::fs::write(&about, r#"{"agentType":"Exp"#).unwrap();
        let (outbox, mut rx) = Outbox::new(64);
        let (stop_tx, stop_rx) = watch::channel(None);
        let task = tokio::spawn(tail(
            "s1".into(),
            dir.path().join("s1.jsonl"),
            outbox,
            Duration::from_millis(20),
            stop_rx,
            mpsc::unbounded_channel().1,
            TailState::new(Arc::new(Claude), now_ms()),
            tokio::sync::mpsc::unbounded_channel().0,
        ));
        tokio::time::sleep(Duration::from_millis(80)).await;
        std::fs::write(&about, r#"{"agentType":"Explore","toolUseId":"t1"}"#).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        stop_tx.send(Some(1)).unwrap();
        task.await.unwrap();
        let mut sent = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let Some(saarthi_proto::node::v2::node_message::Body::Event(a)) = msg.body
                && let Some(r) = a.record
            {
                assert_eq!(r.kind(), RecordKind::Agent);
                let Some(Said::Agent(agent)) = a.event.unwrap().facts.remove(0).body else { panic!("{r:?}") };
                sent.push((r.id, agent.r#type, agent.call));
            }
        }
        assert_eq!(sent, [("a1".into(), "Explore".into(), "t1".into())]);
    }

    /// The lines sent: the link's number, the line's id and whether its usage is with it.
    fn lines_sent(rx: &mut mpsc::Receiver<saarthi_proto::node::v2::NodeMessage>) -> Vec<(u64, String, bool)> {
        let mut out = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let Some(saarthi_proto::node::v2::node_message::Body::Event(a)) = msg.body
                && let Some(r) = a.record.filter(|r| r.kind() == RecordKind::Line)
            {
                let counted = a.event.unwrap().facts.iter().any(|f| matches!(f.body, Some(Said::Usage(_))));
                out.push((a.seq, r.id, counted));
            }
        }
        out
    }

    /// A restarted node reads the whole transcript but
    /// sends only the lines past what the hub acked (item 20); an ack moves that on, kept on
    /// disk; a file shorter than what was acked goes whole again.
    #[tokio::test]
    async fn a_restart_sends_only_the_lines_the_hub_has_not_acked() {
        let dir = tempfile::tempdir().unwrap();
        let transcript = dir.path().join("s1.jsonl");
        let (a, b, c) = (assistant("msg_1", "text"), assistant("msg_2", "text"), assistant("msg_3", "text"));
        std::fs::write(&transcript, format!("{a}\n{b}\n{c}\n")).unwrap();
        let marks = dir.path().join("transcripts.json");
        // what a run of 0.29 kept: the hub has the first two lines
        let two = (a.len() + b.len() + 2) as u64;
        std::fs::write(
            dir.path().join("transcripts-acked.json"),
            serde_json::json!({ transcript.to_string_lossy(): two }).to_string(),
        )
        .unwrap();

        let run = |marks: std::path::PathBuf| {
            let transcript = transcript.clone();
            async move {
                let (outbox, mut rx) = Outbox::new(64);
                outbox.remember_in(marks);
                let (stop_tx, stop_rx) = watch::channel(None);
                let task = tokio::spawn(tail(
                    "s1".into(),
                    transcript,
                    outbox.clone(),
                    Duration::from_millis(20),
                    stop_rx,
                    mpsc::unbounded_channel().1,
                    TailState::new(Arc::new(Claude), now_ms()),
                    tokio::sync::mpsc::unbounded_channel().0,
                ));
                tokio::time::sleep(Duration::from_millis(80)).await;
                stop_tx.send(Some(1)).unwrap();
                task.await.unwrap();
                (outbox, lines_sent(&mut rx))
            }
        };
        let (outbox, sent) = run(marks.clone()).await;
        assert_eq!(sent.iter().map(|e| (e.1.as_str(), e.2)).collect::<Vec<_>>(), [("u-msg_3-text", true)]);
        // the hub acks it: all three are its, and the next start sends nothing
        outbox.acked(sent.last().unwrap().0);
        outbox.save();
        let (_, sent) = run(marks.clone()).await;
        assert!(sent.is_empty(), "{sent:?}");
        // replaced by something shorter: sent whole
        std::fs::write(&transcript, format!("{a}\n")).unwrap();
        let (_, sent) = run(marks).await;
        assert_eq!(sent.len(), 1);
    }

    /// A file as it was before a call is of the call's time, whenever its line is read: retention goes by it.
    #[tokio::test]
    async fn a_file_before_a_call_is_dated_by_the_calls_line() {
        let dir = tempfile::tempdir().unwrap();
        let transcript = dir.path().join("s1.jsonl");
        let line = serde_json::json!({"type": "user", "uuid": "r", "timestamp": "2026-12-01T00:00:00Z", "toolUseResult": {"originalFile": null},
            "message": {"content": [{"type": "tool_result", "tool_use_id": "t", "content": "done"}]}});
        let ((outbox, mut rx), (stop, stopped)) = (Outbox::new(64), watch::channel(None));
        let ((tell, told), seen) = (mpsc::unbounded_channel(), mpsc::unbounded_channel().0);
        let before = Body::Before { call: "t".into(), text: "as it was".into() };
        tell.send(Told { facts: vec![before], read: Read::Later }).unwrap();
        let state = TailState::new(Arc::new(Claude), now_ms());
        let poll = Duration::from_millis(20);
        let task = tokio::spawn(tail("s1".into(), transcript.clone(), outbox, poll, stopped, told, state, seen));
        tokio::time::sleep(Duration::from_millis(60)).await;
        std::fs::write(&transcript, format!("{line}\n")).unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        stop.send(Some(1)).unwrap();
        task.await.unwrap();
        let mut dated = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let Some(saarthi_proto::node::v2::node_message::Body::Event(a)) = msg.body
                && a.record.is_some_and(|r| r.kind() == RecordKind::Before)
            {
                dated.push(a.event.unwrap().time_ms);
            }
        }
        assert_eq!(dated, [1_796_083_200_000]);
    }

    #[tokio::test]
    async fn each_line_comes_with_where_it_ends_across_partial_reads() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let mut f = std::fs::File::create(&path).unwrap();
        write!(f, "ab\ncd").unwrap();
        let mut follow = Follow::default();
        assert_eq!(read_new_lines(&path, &mut follow).await, Some((vec![("ab".to_string(), 3)], false)));
        write!(f, "e\n\nfg\n").unwrap();
        let both = vec![("cde".to_string(), 7), ("fg".to_string(), 11)];
        assert_eq!(read_new_lines(&path, &mut follow).await, Some((both, false)));
        // A long one comes in pieces, a line cut between two of them whole.
        let long = "x".repeat(READ_MAX as usize - 1);
        write!(f, "{long}\nend\n").unwrap();
        assert_eq!(read_new_lines(&path, &mut follow).await, Some((vec![(long, 11 + READ_MAX)], true)));
        assert_eq!(read_new_lines(&path, &mut follow).await, Some((vec![("end".to_string(), 15 + READ_MAX)], false)));
        // It is kept for as long as the node runs, one for each file there ever was.
        assert!(follow.partial.capacity() < 1024, "holds {} bytes", follow.partial.capacity());
    }
}
