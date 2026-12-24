//! Tails the records a harness writes of a session, its subagents' beside them, and turns them into
//! facts ([`Records::facts`]). The lines a conversation is continued from go to the hub, so its copy can
//! rebuild a transcript a node no longer has; the rest are state. The tailer is also where a session's
//! turns are made ([`Turns`]): what the hooks, the registry and the stream say of them is told to it, so
//! that it falls in order with the lines it may outrun.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use saarthi_harness::fact::{Body, Mark, Reason, TaskNews, Turn};
use saarthi_harness::turns::Turns;
use saarthi_harness::{Harness, ParseState, Records};
use saarthi_proto::event::v1::EventSource;
use serde::Serialize;
use sha2::Digest;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::{mpsc, watch};

use crate::outbox::{Outbox, now_ms};

/// Token totals for one model, as `message.usage` names them.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct ModelUsage {
    pub messages: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

/// Usage for one session, main thread and subagents together, as `cost-state` counts it.
#[derive(Debug, Default)]
pub struct Usage {
    seen: HashSet<String>,
    pub by_model: BTreeMap<String, ModelUsage>,
}

impl Usage {
    /// Adds a message's usage unless its id was already counted; true if added.
    fn add(&mut self, u: &saarthi_harness::fact::Usage) -> bool {
        if !self.seen.insert(u.message.clone()) {
            return false;
        }
        let m = self.by_model.entry(u.model.clone()).or_default();
        m.messages += 1;
        m.input_tokens += u.input;
        m.output_tokens += u.output;
        m.cache_read_input_tokens += u.cache_read;
        m.cache_creation_input_tokens += u.cache_write;
        true
    }
}

/// One file being followed: how far it has been read and any partial last line.
struct Follow {
    offset: u64,
    partial: Vec<u8>,
}

/// How far a session's transcripts have been read, kept across a stop so that a resumed
/// session continues where it left off instead of replaying its history.
pub struct TailState {
    harness: Arc<dyn Harness>,
    usage: Usage,
    files: HashMap<PathBuf, Follow>,
    meta: Meta,
    parse: ParseState,
    turns: Turns,
    /// When it was first followed: turns that ended before are history, a fork's copies among them.
    since: i64,
}

impl TailState {
    pub fn new(harness: Arc<dyn Harness>) -> Self {
        Self {
            harness,
            usage: Usage::default(),
            files: HashMap::new(),
            meta: Meta::default(),
            parse: ParseState::default(),
            turns: Turns::default(),
            since: now_ms(),
        }
    }

    /// The node drives the session from `now` on.
    pub fn drive(&mut self, now: i64) {
        self.turns.drive(now);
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
/// from and its git branch, sent as a daemon `meta` event when the best of them changes (phase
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
    fn changed(&mut self) -> Option<String> {
        let best = self.titles.values().find(|(_, t)| !t.is_empty());
        let (source, title) = best.cloned().unwrap_or_default();
        let now = (title, source, self.branch.clone(), self.parent.clone());
        if self.sent.as_ref() == Some(&now) || (now.0.is_empty() && now.2.is_empty() && now.3.is_empty()) {
            return None;
        }
        let payload =
            serde_json::json!({"title": now.0, "title_source": now.1, "git_branch": now.2, "parent_id": now.3})
                .to_string();
        self.sent = Some(now);
        Some(payload)
    }
}

/// What a resume does with a node's transcript that lacks the hub's last line (ADR-0066).
#[derive(Debug, PartialEq)]
pub enum CatchUp {
    /// The hub's copy has the node's last line: append the hub's lines from this index.
    From(usize),
    /// Neither has the other's last line: the copies diverged.
    Fork,
}

/// Whether a raw line is the record `id`, parsed only when it has the id in it at all.
pub fn is_record(records: &dyn Records, raw: &str, id: &str) -> bool {
    raw.contains(id) && records.read(raw, true).is_some_and(|r| r.id == id)
}

/// The id of the last record of a transcript that has one.
pub fn last_id(records: &dyn Records, transcript: &str) -> Option<String> {
    transcript.lines().rev().find_map(|l| records.read(l, true).map(|r| r.id).filter(|id| !id.is_empty()))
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

/// Whether a node behind the hub catches up, from where, or the copies diverged.
pub fn catch_up(records: &dyn Records, hub_lines: &[String], node_last: Option<&str>) -> CatchUp {
    let Some(last) = node_last else {
        return CatchUp::From(0);
    };
    match hub_lines.iter().position(|l| is_record(records, l, last)) {
        Some(i) => CatchUp::From(i + 1),
        None => CatchUp::Fork,
    }
}

/// The session a fork came from. `--fork-session` copies the parent's lines under the new
/// id, so they do not name it, but they keep their ids: the fork's first message is the
/// parent's. Of the transcripts beside it made before it, the earliest that starts with
/// the same message is its origin; only each file's first lines are read.
async fn fork_origin(records: &dyn Records, transcript: &Path, first: &str) -> Option<String> {
    use tokio::io::AsyncBufReadExt;
    let born = |m: &std::fs::Metadata| m.created().or_else(|_| m.modified()).ok();
    let own = born(&tokio::fs::metadata(transcript).await.ok()?)?;
    let mut dir = tokio::fs::read_dir(transcript.parent()?).await.ok()?;
    let mut best: Option<(std::time::SystemTime, String)> = None;
    while let Ok(Some(entry)) = dir.next_entry().await {
        let path = entry.path();
        if path == transcript || path.extension() != transcript.extension() {
            continue;
        }
        let Some(made) = entry.metadata().await.ok().as_ref().and_then(born) else { continue };
        if made >= own || best.as_ref().is_some_and(|(b, _)| made >= *b) {
            continue;
        }
        let Ok(file) = tokio::fs::File::open(&path).await else { continue };
        let mut lines = tokio::io::BufReader::new(file).lines();
        // Its first message, within the bookkeeping lines a transcript starts with.
        for _ in 0..50 {
            let Ok(Some(line)) = lines.next_line().await else { break };
            let Some(spoken) = records.read(&line, true).filter(|r| r.kept && r.spoken) else { continue };
            if spoken.id == first {
                let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
                best = Some((made, id));
            }
            break;
        }
    }
    best.map(|(_, id)| id)
}

/// Follows a session's transcripts until `stop` turns true, then reads once more and returns
/// its state. A fresh state starts at the beginning of each file, so a session that predates
/// the node is backfilled. What other sources say of its turns comes in over `told`; what the lines
/// say of its background shells goes to `tasks`.
#[allow(clippy::too_many_arguments)]
pub async fn tail(
    session_id: String,
    transcript: PathBuf,
    outbox: Outbox,
    poll: Duration,
    mut stop: watch::Receiver<bool>,
    mut told: mpsc::UnboundedReceiver<Told>,
    mut state: TailState,
    tasks: mpsc::UnboundedSender<(String, TaskNews)>,
) -> TailState {
    state.parse.own.clone_from(&session_id);
    let mut t = Tailer { session_id, transcript, outbox, state, tasks };
    let mut next_read = tokio::time::Instant::now();
    loop {
        let stopping = *stop.borrow();
        if stopping || next_read <= tokio::time::Instant::now() {
            t.read().await;
            next_read = tokio::time::Instant::now() + poll;
        }
        let over = t.state.turns.tick(now_ms());
        t.turns(over).await;
        if stopping {
            while let Ok(what) = told.try_recv() {
                t.told(what).await;
            }
            t.see(&Body::Mark(Mark::Gone), now_ms()).await;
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
            self.see(fact, now_ms()).await;
        }
        if told.read == Read::After {
            self.read().await;
        }
    }

    /// Takes a fact for the turns, said at `at`.
    async fn see(&mut self, fact: &Body, at: i64) {
        let said = self.state.turns.see(fact, at, now_ms());
        self.turns(said).await;
    }

    /// Says what a turn came to, as far as v1 has a word for it: an interrupt, which no hook tells. Once,
    /// by the turn's id.
    async fn turns(&self, said: Vec<Turn>) {
        for t in said.into_iter().filter(|t| t.at_ms >= self.state.since) {
            if t.ended.is_some_and(|e| e.reason == Reason::Interrupted) {
                let id = if t.id.is_empty() { t.id } else { format!("interrupted:{}", t.id) };
                let (session, daemon) = (&self.session_id, EventSource::Daemon);
                self.outbox.line(session, daemon, "interrupted", "{}".into(), id).await;
            }
        }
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
                }
            }
        }
        for path in paths {
            let follow = self.state.files.entry(path.clone()).or_insert(Follow { offset: 0, partial: Vec::new() });
            let main = path == self.transcript;
            // What the hub already has of this file is read, for its usage and title, and not
            // sent again (item 20); a file shorter than that was replaced, and goes whole.
            if follow.offset == 0 {
                let len = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
                if len < self.outbox.acked_to(&path) {
                    self.outbox.forget(&path);
                }
            }
            let has = self.outbox.acked_to(&path);
            for (raw, end) in read_new_lines(&path, follow).await {
                self.line(records, &raw, main, (&path, end), end <= has).await;
            }
        }
        self.about().await;
    }

    /// Reads one line, which ends at `at`; `known` when the hub has it.
    async fn line(&mut self, records: &dyn Records, raw: &str, main: bool, at: (&Path, u64), known: bool) {
        let Some(record) = records.read(raw, main) else { return };
        let (id, outbox) = (&self.session_id, &self.outbox);
        if record.kept && !known {
            outbox.transcript_line(id, &record.kind, raw.to_string(), record.id.clone(), at.0, at.1).await;
        }
        if main && record.kept && self.state.meta.first_uuid.is_empty() && record.spoken {
            self.state.meta.first_uuid.clone_from(&record.id);
        }
        for fact in records.facts(&record, &mut self.state.parse) {
            match fact.body {
                Body::Usage(u) => {
                    if self.state.usage.add(&u) && !known {
                        let totals = serde_json::to_string(&self.state.usage.by_model).unwrap_or_default();
                        let line = format!("usage:{}", u.message);
                        self.outbox.line(&self.session_id, EventSource::Daemon, "usage", totals, line).await;
                    }
                }
                Body::Title { .. } | Body::Branch(_) | Body::Parent(_) => self.state.meta.take(fact.body),
                Body::Task(news) => {
                    let _ = self.tasks.send((self.session_id.clone(), news));
                }
                Body::Mark(mark) => {
                    let now = now_ms();
                    let said = self.state.turns.read(&mark, fact.time_ms.unwrap_or(now), now);
                    self.turns(said).await;
                }
                _ => {}
            }
        }
    }

    /// Says what the session is about when that changed.
    async fn about(&mut self) {
        let meta = &mut self.state.meta;
        // A fork's origin, looked for once its first message is in, if its lines named none.
        if !meta.looked && !meta.first_uuid.is_empty() {
            meta.looked = true;
            let harness = self.state.harness.clone();
            if meta.parent.is_empty()
                && let Some(records) = harness.records()
                && let Some(origin) = fork_origin(records, &self.transcript, &meta.first_uuid).await
            {
                meta.parent = origin;
            }
        }
        if let Some(payload) = meta.changed() {
            // Once per distinct value: a node re-reading the transcript sends nothing new.
            let id = format!("meta:{}", hex::encode(&sha2::Sha256::digest(payload.as_bytes())[..8]));
            self.outbox.line(&self.session_id, EventSource::Daemon, "meta", payload, id).await;
        }
    }
}

/// Complete lines appended since the last read, each with where it ends in the file. A file
/// that shrank is read from the start.
async fn read_new_lines(path: &Path, follow: &mut Follow) -> Vec<(String, u64)> {
    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return Vec::new();
    };
    let len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    if len < follow.offset {
        *follow = Follow { offset: 0, partial: Vec::new() };
    }
    if len == follow.offset || file.seek(SeekFrom::Start(follow.offset)).await.is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).await.is_err() {
        return Vec::new();
    }
    // where the held partial line starts in the file
    let start = follow.offset - follow.partial.len() as u64;
    follow.offset += bytes.len() as u64;
    follow.partial.extend_from_slice(&bytes);
    // Only complete lines are decoded, so a character split across two reads stays whole.
    let Some(end) = follow.partial.iter().rposition(|&b| b == b'\n') else {
        return Vec::new();
    };
    let complete: Vec<u8> = follow.partial.drain(..=end).collect();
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_harness::claude::Claude;
    use serde_json::Value;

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

        fn changed(&mut self) -> Option<String> {
            self.0.changed()
        }
    }

    #[test]
    fn a_session_is_titled_by_its_best_source_and_named_over_generated() {
        let mut m = About::of("");
        assert_eq!(m.changed(), None, "nothing known yet");
        m.observe(r#"{"type":"user","uuid":"a","gitBranch":"main","message":{"content":"hi"}}"#);
        m.observe(r#"{"type":"ai-title","aiTitle":"Fix the parser","sessionId":"s"}"#);
        let v: Value = serde_json::from_str(&m.changed().unwrap()).unwrap();
        assert_eq!(
            (v["title"].as_str(), v["title_source"].as_str(), v["git_branch"].as_str()),
            (Some("Fix the parser"), Some("ai-title"), Some("main"))
        );
        m.observe(r#"{"type":"ai-title","aiTitle":"Fix the parser","sessionId":"s"}"#);
        assert_eq!(m.changed(), None, "the same again sends nothing");
        m.observe(r#"{"type":"agent-name","agentName":"Parser rework","sessionId":"s"}"#);
        let v: Value = serde_json::from_str(&m.changed().unwrap()).unwrap();
        assert_eq!((v["title"].as_str(), v["title_source"].as_str()), (Some("Parser rework"), Some("name")));
        // A name cleared falls back to the generated title (after the parent, below).
        m.observe(r#"{"type":"agent-name","agentName":"","sessionId":"s"}"#);
        let v: Value = serde_json::from_str(&m.changed().unwrap()).unwrap();
        assert_eq!(v["title"], "Fix the parser");
    }

    #[test]
    fn a_node_behind_catches_up_and_one_that_diverged_forks() {
        let hub: Vec<String> =
            ["a", "b", "c", "d"].iter().map(|u| format!(r#"{{"type":"user","uuid":"{u}"}}"#)).collect();
        let node = "{\"type\":\"mode\"}\n{\"type\":\"user\",\"uuid\":\"a\"}\n{\"type\":\"user\",\"uuid\":\"b\"}\n{\"type\":\"custom-title\"}\n";
        assert_eq!(last_id(&Claude, node).as_deref(), Some("b"));
        assert_eq!(catch_up(&Claude, &hub, last_id(&Claude, node).as_deref()), CatchUp::From(2));
        assert_eq!(catch_up(&Claude, &hub, Some("x")), CatchUp::Fork);
        assert_eq!(catch_up(&Claude, &hub, None), CatchUp::From(0));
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

    #[tokio::test]
    async fn a_fork_is_traced_to_the_earliest_transcript_that_starts_like_it() {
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
        assert_eq!(fork_origin(&Claude, &fork, "m1").await.as_deref(), Some("original"));
        // The original has none: what starts like it came after it.
        assert_eq!(fork_origin(&Claude, &dir.path().join("original.jsonl"), "m1").await, None);
        assert_eq!(fork_origin(&Claude, &dir.path().join("unrelated.jsonl"), "m9").await, None);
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
        let v: Value = serde_json::from_str(&m.changed().unwrap()).unwrap();
        assert_eq!(v["parent_id"], "parent");
        let mut fresh = About::of("s");
        fresh.observe(r#"{"type":"user","uuid":"a","sessionId":"s","gitBranch":"main","message":{"content":"hi"}}"#);
        let v: Value = serde_json::from_str(&fresh.changed().unwrap()).unwrap();
        assert_eq!(v["parent_id"], "");
    }

    #[test]
    fn usage_counts_each_message_once() {
        // Two content blocks of one message, then a second message: the EXP-20261016-rq1402 work5 case.
        let mut usage = Usage::default();
        let mut add = |raw: &str| {
            let facts = Claude.facts(&Claude.read(raw, true).unwrap(), &mut ParseState::default());
            facts.into_iter().any(|f| matches!(f.body, Body::Usage(u) if usage.add(&u)))
        };
        assert!(add(&assistant("msg_1", "thinking")));
        assert!(!add(&assistant("msg_1", "text")));
        assert!(add(&assistant("msg_2", "text")));
        let m = &usage.by_model["claude-opus-5-5"];
        assert_eq!(m.messages, 2);
        assert_eq!(m.output_tokens, 560);
        assert_eq!(m.cache_read_input_tokens, 70642);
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
        let (stop_tx, stop_rx) = watch::channel(false);
        let task = tokio::spawn(tail(
            "s1".into(),
            transcript.clone(),
            outbox,
            Duration::from_millis(20),
            stop_rx,
            mpsc::unbounded_channel().1,
            TailState::new(Arc::new(Claude)),
            tokio::sync::mpsc::unbounded_channel().0,
        ));
        tokio::time::sleep(Duration::from_millis(60)).await;
        writeln!(main, "{}", &line[20..]).unwrap();
        std::fs::write(sub.join("agent-x.jsonl"), assistant("msg_2", "text") + "\n").unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        stop_tx.send(true).unwrap();
        task.await.unwrap();

        let mut kinds = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let Some(saarthi_proto::node::v2::node_message::Body::Event(e)) = msg.body {
                kinds.push(e.kind);
            }
        }
        assert_eq!(kinds, ["assistant", "usage", "assistant", "usage"]);
    }

    /// A restarted node reads the whole transcript (its usage still counts every message) but
    /// sends only the lines past what the hub acked (item 20); an ack moves that on, kept on
    /// disk; a file shorter than what was acked goes whole again.
    #[tokio::test]
    async fn a_restart_sends_only_the_lines_the_hub_has_not_acked() {
        let dir = tempfile::tempdir().unwrap();
        let transcript = dir.path().join("s1.jsonl");
        let (a, b, c) = (assistant("msg_1", "text"), assistant("msg_2", "text"), assistant("msg_3", "text"));
        std::fs::write(&transcript, format!("{a}\n{b}\n{c}\n")).unwrap();
        let marks = dir.path().join("acked.json");
        // what an earlier run kept: the hub has the first two lines
        let two = (a.len() + b.len() + 2) as u64;
        std::fs::write(&marks, serde_json::json!({ transcript.to_string_lossy(): two }).to_string()).unwrap();

        let run = |marks: std::path::PathBuf| {
            let transcript = transcript.clone();
            async move {
                let (outbox, mut rx) = Outbox::new(64);
                outbox.remember_in(marks);
                let (stop_tx, stop_rx) = watch::channel(false);
                let task = tokio::spawn(tail(
                    "s1".into(),
                    transcript,
                    outbox.clone(),
                    Duration::from_millis(20),
                    stop_rx,
                    mpsc::unbounded_channel().1,
                    TailState::new(Arc::new(Claude)),
                    tokio::sync::mpsc::unbounded_channel().0,
                ));
                tokio::time::sleep(Duration::from_millis(80)).await;
                stop_tx.send(true).unwrap();
                let state = task.await.unwrap();
                let mut sent = Vec::new();
                while let Ok(msg) = rx.try_recv() {
                    if let Some(saarthi_proto::node::v2::node_message::Body::Event(e)) = msg.body {
                        sent.push((e.seq, e.kind, e.line_id));
                    }
                }
                (outbox, sent, state)
            }
        };
        let (outbox, sent, state) = run(marks.clone()).await;
        let lines: Vec<&str> = sent.iter().filter(|e| e.1 == "assistant").map(|e| e.2.as_str()).collect();
        assert_eq!(lines, ["u-msg_3-text"], "only the line the hub lacks");
        assert_eq!(state.usage.by_model["claude-opus-5-5"].messages, 3, "every message still counted");
        // the hub acks it: all three are its, and the next start sends nothing
        outbox.acked(sent.last().unwrap().0);
        outbox.save();
        let (_, sent, _) = run(marks.clone()).await;
        assert!(sent.iter().all(|e| e.1 != "assistant"), "{sent:?}");
        // replaced by something shorter: sent whole
        std::fs::write(&transcript, format!("{a}\n")).unwrap();
        let (_, sent, _) = run(marks).await;
        assert_eq!(sent.iter().filter(|e| e.1 == "assistant").count(), 1);
    }

    #[tokio::test]
    async fn each_line_comes_with_where_it_ends_across_partial_reads() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let mut f = std::fs::File::create(&path).unwrap();
        write!(f, "ab\ncd").unwrap();
        let mut follow = Follow { offset: 0, partial: Vec::new() };
        assert_eq!(read_new_lines(&path, &mut follow).await, vec![("ab".to_string(), 3)]);
        write!(f, "e\n\nfg\n").unwrap();
        assert_eq!(read_new_lines(&path, &mut follow).await, vec![("cde".to_string(), 7), ("fg".to_string(), 11)]);
    }
}
