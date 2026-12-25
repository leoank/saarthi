//! Everything the node tells the hub goes through the outbox as a `NodeMessage`. Events get
//! their per-node sequence number and time here, so the order the hub sees is the order the
//! node observed.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use saarthi_proto::event::v1::{HealthSample, PendingClosed, PendingRequest, ReleaseReason, Session};
use saarthi_proto::event::v2::{Event, Fact, Record};
use saarthi_proto::node::v2::{Arrival, CommandResult, NodeMessage, node_message::Body};
use tokio::sync::{Mutex, Notify, mpsc};

use crate::ids::Ids;

#[derive(Clone)]
pub struct Outbox {
    tx: mpsc::Sender<NodeMessage>,
    // Held from numbering to sending, so events enter the channel in seq order.
    seq: Arc<Mutex<u64>>,
    marks: Arc<std::sync::Mutex<Marks>>,
    ids: Arc<Ids>,
    /// Told when lines were acknowledged, for whoever waits to send more.
    room: Arc<Notify>,
}

/// How far into each transcript file the hub has acknowledged lines (phase PHS-20261214-rk9bm8
/// item 20, EXP-20261216-jbnhg2): a restarted node reads its transcripts from the start, for
/// their usage and titles, but sends only the lines past this. A line counts once the hub acked
/// its event, so one sent but not acked when the node stopped is sent again. Kept in the
/// node's state directory.
#[derive(Default)]
struct Marks {
    /// Lines sent and not yet acked: their event's seq, file and where the line ends.
    sent: std::collections::VecDeque<(u64, std::path::PathBuf, u64)>,
    acked: std::collections::HashMap<std::path::PathBuf, u64>,
    /// How many lines may be on their way: more are not read until the hub has some of those, as they stay
    /// where they are. Without a limit, until the link sets one.
    most: Option<usize>,
    file: Option<std::path::PathBuf>,
    dirty: bool,
}

impl Marks {
    fn save(&mut self) {
        let Some(file) = &self.file else { return };
        if !self.dirty {
            return;
        }
        let map: std::collections::BTreeMap<String, u64> =
            self.acked.iter().map(|(p, o)| (p.to_string_lossy().into_owned(), *o)).collect();
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::to_vec(&map).unwrap_or_default()).is_ok()
            && std::fs::rename(&tmp, file).is_ok()
        {
            self.dirty = false;
        }
    }
}

/// Where numbering starts: the time in microseconds, so a restarted node continues above
/// every seq it sent before (unless the clock went back or it sent over a million events a
/// second), and the hub's "already stored" check by seq stays correct across restarts.
fn first_seq() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(0)
}

impl Outbox {
    pub fn new(capacity: usize) -> (Self, mpsc::Receiver<NodeMessage>) {
        let (tx, rx) = mpsc::channel(capacity);
        (
            Self {
                tx,
                seq: Arc::new(Mutex::new(first_seq())),
                marks: Default::default(),
                ids: Default::default(),
                room: Default::default(),
            },
            rx,
        )
    }

    /// What its sessions are called at the hub: here they still go by their harness's ids.
    pub fn ids(&self) -> &Ids {
        &self.ids
    }

    /// Keeps how far the hub has acknowledged each transcript in `file`, reading what an
    /// earlier run kept there; files no longer on disk are forgotten.
    pub fn remember_in(&self, file: std::path::PathBuf) {
        let mut m = self.marks.lock().unwrap();
        let kept: std::collections::BTreeMap<String, u64> =
            std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        m.acked = kept.into_iter().map(|(p, o)| (std::path::PathBuf::from(p), o)).filter(|(p, _)| p.exists()).collect();
        m.file = Some(file);
    }

    /// How far into `path` the hub has every line, as far as this node knows.
    pub fn acked_to(&self, path: &std::path::Path) -> u64 {
        self.marks.lock().unwrap().acked.get(path).copied().unwrap_or(0)
    }

    /// The hub has all of `path` up to `end`, which came from it or is a fork's, inherited there from its
    /// parent (ADR-0099): it is read and not sent.
    pub fn holds(&self, path: &std::path::Path, end: u64) {
        let mut m = self.marks.lock().unwrap();
        m.acked.insert(path.to_path_buf(), end);
        m.dirty = true;
        m.save();
    }

    /// `path` is shorter than what was acked of it: it was replaced, so all of it is sent.
    pub fn forget(&self, path: &std::path::Path) {
        let mut m = self.marks.lock().unwrap();
        if m.acked.remove(path).is_some() {
            m.dirty = true;
        }
    }

    /// The hub acknowledged every event up to `seq`: the lines among them are its now. Kept
    /// on disk with `save`.
    pub fn acked(&self, seq: u64) {
        let mut m = self.marks.lock().unwrap();
        self.room.notify_waiters();
        while m.sent.front().is_some_and(|(s, _, _)| *s <= seq) {
            let (_, path, end) = m.sent.pop_front().expect("not empty");
            let at = m.acked.entry(path).or_insert(0);
            if end > *at {
                *at = end;
                m.dirty = true;
            }
        }
    }

    /// The hub holds nothing of this node (a new hub, or its database lost): everything is
    /// sent again.
    pub fn forget_all(&self) {
        let mut m = self.marks.lock().unwrap();
        m.sent.clear();
        self.room.notify_waiters();
        if !m.acked.is_empty() {
            m.acked.clear();
            m.dirty = true;
        }
    }

    /// Writes what was acked since the last save.
    pub fn save(&self) {
        self.marks.lock().unwrap().save();
    }

    /// At most `lines` lines are on their way to the hub from now on.
    pub fn lines_at_most(&self, lines: usize) {
        self.marks.lock().unwrap().most = Some(lines.max(1));
    }

    /// Waits until one more line may be sent.
    async fn room(&self) {
        loop {
            let told = self.room.notified();
            tokio::pin!(told);
            told.as_mut().enable();
            {
                let m = self.marks.lock().unwrap();
                if m.most.is_none_or(|most| m.sent.len() < most) {
                    return;
                }
            }
            told.await;
        }
    }

    /// What is said of a session with no record behind it.
    pub async fn said(&self, session: &str, facts: Vec<Fact>) {
        self.arrival(session, now_ms(), facts, None, None).await;
    }

    /// A record of the harness's with what was read from it, written at `time_ms`. For a line, where it
    /// ends in which file: its acknowledgement moves how far the hub has that file (`acked_to`).
    pub async fn record(
        &self,
        session: &str,
        record: Record,
        facts: Vec<Fact>,
        time_ms: i64,
        line: Option<(&std::path::Path, u64)>,
    ) {
        self.arrival(session, time_ms, facts, Some(record), line).await;
    }

    async fn arrival(
        &self,
        session: &str,
        time_ms: i64,
        facts: Vec<Fact>,
        record: Option<Record>,
        line: Option<(&std::path::Path, u64)>,
    ) {
        if line.is_some() {
            self.room().await;
        }
        let mut seq = self.seq.lock().await;
        *seq += 1;
        if let Some((path, end)) = line {
            self.marks.lock().unwrap().sent.push_back((*seq, path.to_path_buf(), end));
        }
        let event = Event { session: session.into(), time_ms, facts, ..Default::default() };
        self.send(Body::Event(Arrival { seq: *seq, event: Some(event), record })).await;
    }

    pub async fn session(&self, session: Session) {
        self.send(Body::Session(session)).await;
    }

    pub async fn health(&self, sample: HealthSample) {
        self.send(Body::Health(sample)).await;
    }

    pub async fn pending(&self, request: PendingRequest) {
        self.send(Body::Pending(request)).await;
    }

    pub async fn pending_closed(&self, pending_id: &str, reason: ReleaseReason) {
        self.send(Body::PendingClosed(PendingClosed { pending_id: pending_id.to_string(), reason: reason.into() }))
            .await;
    }

    pub async fn command_result(&self, result: CommandResult) {
        self.send(Body::CommandResult(result)).await;
    }

    async fn send(&self, body: Body) {
        // The receiver only goes away when the node is shutting down.
        let _ = self.tx.send(NodeMessage { body: Some(body) }).await;
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
