//! Everything the node tells the hub goes through the outbox as a `NodeMessage`. Events get
//! their per-node sequence number and time here, so the order the hub sees is the order the
//! node observed.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use saarthi_proto::event::v1::{HealthSample, PendingClosed, PendingRequest, Session};
use saarthi_proto::event::v2::{Event, Fact, Record};
use saarthi_proto::node::v2::{Arrival, Begun, CommandResult, Harnesses, NodeMessage, node_message::Body};
use tokio::sync::{Mutex, Notify, mpsc, watch};

use crate::heard::{Heard, News};
use crate::ids::Ids;

#[derive(Clone)]
pub struct Outbox {
    tx: mpsc::Sender<NodeMessage>,
    // Held from numbering to sending, so events enter the channel in seq order.
    seq: Arc<Mutex<u64>>,
    marks: Arc<std::sync::Mutex<Marks>>,
    ids: Arc<Ids>,
    /// What numbering started above.
    first: u64,
    /// Told when lines were acknowledged, for whoever waits to send more.
    room: Arc<Notify>,
    /// Taken by whoever sends a line.
    lines: Arc<Mutex<()>>,
    /// By session, what no transcript has of a time whose lines go again: it goes after them.
    held: Arc<std::sync::Mutex<HashMap<String, VecDeque<Arrival>>>>,
    /// Taken by whoever sends some of that.
    releasing: Arc<Mutex<()>>,
    /// For one who reads transcripts, which reading of them it is.
    reading: Option<u64>,
    heard: Arc<Heard>,
    hub: watch::Sender<Hub>,
}

/// How the hub stands to this node, for whoever answers at the machine itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hub {
    /// The node is linked, and the hub has what waited for it then.
    Here,
    Away {
        since_ms: i64,
        /// It is there, and takes this node's credential no more.
        refused: bool,
    },
}

/// How far into each transcript file the hub has acknowledged lines (phase PHS-20261214-rk9bm8
/// item 20, EXP-20261216-jbnhg2): a restarted node reads its transcripts from the start, for
/// their usage and titles, but sends only the lines past this. A line counts once the hub acked
/// its event, so one sent but not acked when the node stopped is sent again. Kept in the
/// node's state directory, with every file the node has begun to read: one that is longer than what is
/// acknowledged of it is still to be sent, whatever became of its session or of the node since.
#[derive(Default)]
struct Marks {
    /// Lines sent and not yet acked, and `bytes` of them.
    sent: VecDeque<Sent>,
    bytes: usize,
    /// Files read to where they end now, past the last line for the hub: with which event it has all of that.
    read: HashMap<PathBuf, (u64, u64)>,
    acked: HashMap<PathBuf, u64>,
    /// The highest number the hub has acknowledged: a hub that has less is an earlier one, put back.
    acked_seq: u64,
    /// The hub is another than the one that is told of here, whatever it says it has.
    anew: bool,
    /// The files written to since then, that are not among these, are yet to be looked for.
    looked_ms: i64,
    /// The same of a harness that was not there yet when the others' were looked for.
    unseen: BTreeMap<String, i64>,
    /// How often everything was to be sent again: see [`Outbox::reader`].
    reading: u64,
    /// What is added to a number given here before it goes on the link, for a clock that went back.
    shift: u64,
    /// How many lines may be on their way, and how many bytes of them: more are not read until the hub has
    /// some of those, as they stay where they are. Without a limit, until the link sets one.
    most: Option<(usize, usize)>,
    file: Option<PathBuf>,
    dirty: bool,
}

/// A line on its way: its event's seq, its size, its file and where it ends there.
struct Sent {
    seq: u64,
    bytes: usize,
    path: PathBuf,
    end: u64,
}

impl Marks {
    /// The hub has `path` up to `end`.
    fn reaches(&mut self, path: PathBuf, end: u64) {
        let at = self.acked.entry(path).or_insert(0);
        if end > *at {
            *at = end;
            self.dirty = true;
        }
    }

    fn save(&mut self) {
        let Some(file) = &self.file else { return };
        if !self.dirty {
            return;
        }
        let files = self.acked.iter().map(|(p, o)| (p.to_string_lossy().into_owned(), *o)).collect();
        let (looked_ms, unseen) = (self.looked_ms, self.unseen.clone());
        let kept = Kept { acked_seq: self.acked_seq, anew: self.anew, looked_ms, unseen, files };
        let tmp = file.with_extension("json.tmp");
        let write = || {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec(&kept)?)?;
            // Before it takes the other's place: a machine that loses its power has the old one or this.
            f.sync_all()?;
            std::fs::rename(&tmp, file)
        };
        self.dirty = write().is_err();
    }
}

/// The marks on disk.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Kept {
    acked_seq: u64,
    anew: bool,
    looked_ms: i64,
    #[serde(default)]
    unseen: BTreeMap<String, i64>,
    files: BTreeMap<String, u64>,
}

/// Where a node of 0.29 and before kept its marks, beside today's: the files alone, and how far the hub had
/// each.
const MARKS_OF_029: &str = "transcripts-acked.json";

/// How long before such a node last wrote them a session may have ended of which its hub has nothing: what a
/// hub that was away or slow had not acknowledged was in that node's memory alone.
const UNSENT_MS: i64 = 3_600_000;

/// Where numbering starts: the time in microseconds, so a restarted node continues above
/// every seq it sent before (unless the clock went back or it sent over a million events a
/// second), and the hub's "already stored" check by seq stays correct across restarts. A clock that went
/// back is made up for when the node meets the hub ([`Outbox::above`]).
fn first_seq() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(0)
}

impl Outbox {
    pub fn new(capacity: usize) -> (Self, mpsc::Receiver<NodeMessage>) {
        let (tx, rx) = mpsc::channel(capacity);
        let first = first_seq();
        (
            Self {
                tx,
                seq: Arc::new(Mutex::new(first)),
                first,
                marks: Default::default(),
                ids: Default::default(),
                room: Default::default(),
                lines: Default::default(),
                held: Default::default(),
                releasing: Default::default(),
                reading: None,
                heard: Default::default(),
                hub: watch::Sender::new(Hub::Away { since_ms: now_ms(), refused: false }),
            },
            rx,
        )
    }

    /// What is said, for a second reader.
    pub fn heard(&self) -> &Heard {
        &self.heard
    }

    /// How the hub stands, now and as it changes.
    pub fn hub(&self) -> watch::Receiver<Hub> {
        self.hub.subscribe()
    }

    pub(crate) fn hub_is_here(&self) {
        self.hub.send_replace(Hub::Here);
    }

    /// The link broke, or could not be made.
    pub(crate) fn hub_is_away(&self, refused: bool) {
        self.hub.send_if_modified(|hub| {
            let since_ms = if let Hub::Away { since_ms, .. } = hub { *since_ms } else { now_ms() };
            let was = std::mem::replace(hub, Hub::Away { since_ms, refused });
            was != *hub
        });
    }

    /// What its sessions are called at the hub: here they still go by their harness's ids.
    pub fn ids(&self) -> &Ids {
        &self.ids
    }

    /// Keeps how far the hub has acknowledged each transcript in `file`, reading what an
    /// earlier run kept there; files no longer on disk are forgotten. What a node of 0.29 left beside it is
    /// taken over the first time, as the hub's record was. When it is there again, such a node has run since,
    /// with a hub that never heard of what was acknowledged here: then everything is sent again. So it is when
    /// the file is there and cannot be read, and what is owed is looked for since a node first ran here.
    pub fn remember_in(&self, file: PathBuf) {
        let mut m = self.marks.lock().unwrap();
        let read = |path: &Path| std::fs::read(path).ok();
        let old = file.with_file_name(MARKS_OF_029);
        let own = match std::fs::read(&file).map(|b| serde_json::from_slice::<Kept>(&b).map_err(Into::into)) {
            Ok(Ok(own)) => Some(own),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Ok(Err(e)) | Err(e) => {
                tracing::error!(file = %file.display(), error = %e, "how far the hub has each transcript cannot be read: all are sent again");
                let began = file.parent().and_then(|dir| dir.metadata().ok()?.created().ok());
                let looked_ms = began.and_then(crate::disk::ms).unwrap_or(0);
                Some(Kept { anew: true, looked_ms, ..Default::default() })
            }
        };
        let theirs: Option<BTreeMap<String, u64>> = read(&old).map(|b| serde_json::from_slice(&b).unwrap_or_default());
        let before = crate::disk::written_ms(&old).unwrap_or_else(now_ms) - UNSENT_MS;
        let kept = match (own, theirs) {
            (Some(own), None) => own,
            // A hub that has nothing at all is behind one that has some of them.
            (None, Some(files)) => {
                Kept { acked_seq: u64::from(!files.is_empty()), looked_ms: before, files, ..Default::default() }
            }
            (Some(mut own), Some(theirs)) => {
                tracing::info!("a node of 0.29 or before has run here since: every transcript is sent again");
                own.files.extend(theirs);
                own.files.values_mut().for_each(|at| *at = 0);
                Kept { anew: true, looked_ms: before.min(own.looked_ms), ..own }
            }
            (None, None) => Kept { looked_ms: now_ms(), ..Default::default() },
        };
        (m.acked_seq, m.anew, m.looked_ms) = (kept.acked_seq, kept.anew, kept.looked_ms);
        m.unseen = kept.unseen;
        m.acked = kept.files.into_iter().map(|(p, o)| (PathBuf::from(p), o)).filter(|(p, _)| p.exists()).collect();
        (m.file, m.dirty) = (Some(file), true);
        m.save();
        if !m.dirty {
            let _ = std::fs::remove_file(old);
        }
    }

    /// How far into `path` the hub has every line, as far as this node knows.
    pub fn acked_to(&self, path: &Path) -> u64 {
        self.marks.lock().unwrap().acked.get(path).copied().unwrap_or(0)
    }

    /// The hub has all of `path` up to `end`, which came from it or is a fork's, inherited there from its
    /// parent (ADR-0099): it is read and not sent.
    pub fn holds(&self, path: &Path, end: u64) {
        let mut m = self.marks.lock().unwrap();
        m.acked.insert(path.to_path_buf(), end);
        m.dirty = true;
        m.save();
    }

    /// The file at `from`, or the files in it, are at `to` now.
    pub fn moved(&self, from: &Path, to: &Path) {
        let mut m = self.marks.lock().unwrap();
        let (gone, kept) = std::mem::take(&mut m.acked).into_iter().partition(|(p, _)| p.starts_with(from));
        m.acked = kept;
        let gone: HashMap<PathBuf, u64> = gone;
        // Of itself the path is empty, and joined it would end in a slash.
        let there = |p: PathBuf| match p.strip_prefix(from).expect("it starts with it") {
            p if p.as_os_str().is_empty() => to.to_path_buf(),
            p => to.join(p),
        };
        m.acked.extend(gone.into_iter().map(|(p, end)| (there(p), end)));
        m.dirty = true;
        m.save();
    }

    /// The node reads `path` from here on. Kept at once, as its session may be over by the time the hub or
    /// the node is back.
    pub fn follows(&self, path: &Path) {
        let mut m = self.marks.lock().unwrap();
        if !m.acked.contains_key(path) {
            m.acked.insert(path.to_path_buf(), 0);
            m.dirty = true;
            m.save();
        }
    }

    /// `path` was read up to `end`, and what the hub is to have of that was sent: with the last of it the hub
    /// has all, though lines follow that are not for it.
    pub fn read_to(&self, path: &Path, end: u64) {
        let mut m = self.marks.lock().unwrap();
        if !self.counts(&m) || m.acked.get(path).is_some_and(|at| *at >= end) {
            return;
        }
        match m.sent.back().map(|s| s.seq) {
            // At each poll again, so only a change of it counts: it would never be reached otherwise.
            Some(_) if m.read.get(path).is_some_and(|(_, to)| *to == end) => {}
            Some(seq) => drop(m.read.insert(path.to_path_buf(), (seq, end))),
            None => {
                m.acked.insert(path.to_path_buf(), end);
                m.dirty = true;
            }
        }
    }

    /// Since when a transcript may have been written that this node never read.
    pub fn looked(&self, harness: &str) -> i64 {
        let m = self.marks.lock().unwrap();
        m.unseen.get(harness).copied().unwrap_or(m.looked_ms)
    }

    /// These were found, and with them all that were written up to `at` are among [`Self::files`], but for those of the
    /// harnesses `unseen`.
    pub fn have_looked(&self, at: i64, found: Vec<PathBuf>, unseen: Vec<String>) {
        let mut m = self.marks.lock().unwrap();
        let since = |h: String| (m.unseen.get(&h).copied().unwrap_or(m.looked_ms), h);
        m.unseen = unseen.into_iter().map(since).map(|(at, h)| (h, at)).collect();
        for file in found {
            m.acked.entry(file).or_insert(0);
        }
        (m.looked_ms, m.dirty) = (at, true);
        m.save();
    }

    /// Every file the node has read, and how far the hub has it.
    pub fn files(&self) -> HashMap<PathBuf, u64> {
        self.marks.lock().unwrap().acked.clone()
    }

    /// `path` is shorter than what was acked of it, or another file by now: it was replaced, so all of it is
    /// sent, and what is still to be acknowledged of the one before counts for nothing.
    pub fn forget(&self, path: &Path) {
        let mut m = self.marks.lock().unwrap();
        if !self.counts(&m) {
            return;
        }
        m.sent.iter_mut().filter(|s| s.path == path).for_each(|s| s.end = 0);
        m.read.remove(path);
        m.acked.insert(path.to_path_buf(), 0);
        m.dirty = true;
    }

    /// The hub acknowledged every event up to `seq`: the lines among them are its now. Kept
    /// on disk with `save`.
    pub fn acked(&self, seq: u64) {
        let mut m = self.marks.lock().unwrap();
        self.room.notify_waiters();
        if seq > m.acked_seq {
            (m.acked_seq, m.dirty) = (seq, true);
        }
        let given = seq.saturating_sub(m.shift);
        while m.sent.front().is_some_and(|s| s.seq <= given) {
            let Sent { bytes, path, end, .. } = m.sent.pop_front().expect("not empty");
            m.bytes -= bytes;
            m.reaches(path, end);
        }
        let read: Vec<PathBuf> = m.read.iter().filter(|(_, (s, _))| *s <= given).map(|(p, _)| p.clone()).collect();
        for path in read {
            let (_, end) = m.read.remove(&path).expect("found there");
            m.reaches(path, end);
        }
    }

    /// The hub had acknowledged everything up to `seq` to an earlier run, which may not have come to say so in
    /// the marks.
    pub fn had_acked(&self, seq: u64) {
        let mut m = self.marks.lock().unwrap();
        m.acked_seq = m.acked_seq.max(seq);
    }

    /// Whether the hub, which has this node's events up to `last_seq`, has less than it once acknowledged:
    /// its database is a new one, or an earlier one put back.
    pub fn is_behind(&self, last_seq: u64) -> bool {
        let m = self.marks.lock().unwrap();
        m.anew || last_seq < m.acked_seq
    }

    /// The same outbox for one who reads transcripts from now on: once everything is to be sent again, no
    /// line of theirs goes any more and nothing they say of a file counts, however late they hear that they are
    /// to stop.
    pub fn reader(&self) -> Self {
        let reading = Some(self.marks.lock().unwrap().reading);
        Self { reading, ..self.clone() }
    }

    /// Whether what this one reads is still asked for.
    fn counts(&self, m: &Marks) -> bool {
        self.reading.is_none_or(|n| n == m.reading)
    }

    /// Every file is to be sent again from its start, to a hub that has this node's events up to `last_seq`, by
    /// readers yet to come. The lines of earlier ones are in the channel after this, or never will be; it is to
    /// be emptied meanwhile, as one may wait to put its line there. On disk with the next [`Self::save`].
    pub async fn forget_all(&self, last_seq: u64) {
        let _none_between = self.seq.lock().await;
        let mut m = self.marks.lock().unwrap();
        m.sent.clear();
        m.read.clear();
        (m.bytes, m.reading) = (0, m.reading + 1);
        self.room.notify_waiters();
        m.acked.values_mut().for_each(|at| *at = 0);
        (m.dirty, m.anew, m.acked_seq) = (true, false, last_seq);
    }

    /// Keeps what is to go after the lines of its session.
    pub fn hold(&self, events: impl IntoIterator<Item = Arrival>) {
        let mut held = self.held.lock().unwrap();
        for a in events {
            let session = a.event.as_ref().map(|e| e.session.clone()).unwrap_or_default();
            held.entry(session).or_default().push_back(a);
        }
    }

    /// The sessions of which something is held.
    pub fn held(&self) -> Vec<String> {
        self.held.lock().unwrap().keys().cloned().collect()
    }

    /// The lines of `session` are on their way: what was held for them goes now.
    pub async fn release(&self, session: &str) {
        if !self.held.lock().unwrap().contains_key(session) {
            return;
        }
        let _one = self.releasing.lock().await;
        while self.counts(&self.marks.lock().unwrap()) {
            // Gone from here only once it is on its way, as the reader may be stopped meanwhile.
            let next = self.held.lock().unwrap().get(session).and_then(|q| q.front().cloned());
            let Some(a) = next else {
                self.held.lock().unwrap().remove(session);
                break;
            };
            self.number_and_send(a.event.unwrap_or_default(), a.record, None).await;
            if let Some(q) = self.held.lock().unwrap().get_mut(session) {
                q.pop_front();
            }
        }
    }

    /// The number an event goes on the link with.
    pub fn number(&self, seq: u64) -> u64 {
        seq + self.marks.lock().unwrap().shift
    }

    /// Everything numbered since the node started goes above `seq`: how much is added to what has a number
    /// already.
    pub fn above(&self, seq: u64) -> u64 {
        let mut m = self.marks.lock().unwrap();
        let more = (seq + 1).saturating_sub(self.first + m.shift);
        m.shift += more;
        more
    }

    /// The highest number the hub has acknowledged, as far as this node knows.
    pub fn acked_seq(&self) -> u64 {
        self.marks.lock().unwrap().acked_seq
    }

    /// Writes what was acked since the last save.
    pub fn save(&self) {
        self.marks.lock().unwrap().save();
    }

    /// At most `lines` lines are on their way to the hub from now on, and `bytes` bytes of them; one always
    /// may be.
    pub fn lines_at_most(&self, lines: usize, bytes: usize) {
        self.marks.lock().unwrap().most = Some((lines, bytes));
    }

    /// Waits until one more line of `bytes` may be sent.
    async fn room(&self, bytes: usize) {
        loop {
            let told = self.room.notified();
            tokio::pin!(told);
            told.as_mut().enable();
            {
                let m = self.marks.lock().unwrap();
                let fits = |(lines, most): (usize, usize)| m.sent.len() < lines && m.bytes + bytes <= most;
                if m.sent.is_empty() || m.most.is_none_or(fits) {
                    return;
                }
            }
            told.await;
        }
    }

    /// What is said of a session with no record behind it.
    pub async fn said(&self, session: &str, facts: Vec<Fact>) {
        self.said_at(session, facts, now_ms()).await;
    }

    /// The same of what happened at `time_ms`, and is read later.
    pub async fn said_at(&self, session: &str, facts: Vec<Fact>, time_ms: i64) {
        self.arrival(session, time_ms, facts, None, None).await;
    }

    /// A record of the harness's with what was read from it, written at `time_ms`. For a line, where it
    /// ends in which file: its acknowledgement moves how far the hub has that file (`acked_to`).
    pub async fn record(
        &self,
        session: &str,
        record: Record,
        facts: Vec<Fact>,
        time_ms: i64,
        line: Option<(&Path, u64)>,
    ) {
        self.arrival(session, time_ms, facts, Some(record), line).await;
    }

    async fn arrival(
        &self,
        session: &str,
        time_ms: i64,
        facts: Vec<Fact>,
        record: Option<Record>,
        line: Option<(&Path, u64)>,
    ) {
        let event = Event { session: session.into(), time_ms, facts, ..Default::default() };
        self.number_and_send(event, record, line).await;
    }

    /// How a session was begun, for a hub that was away then.
    pub(crate) async fn begun(&self, session: &str, begun: Begun) {
        let mut seq = self.seq.lock().await;
        *seq += 1;
        let event = Event { session: session.into(), time_ms: now_ms(), ..Default::default() };
        let arrival = Arrival { seq: *seq, event: Some(event), record: None, begun: Some(begun) };
        self.send(Body::Event(arrival)).await;
    }

    async fn number_and_send(&self, event: Event, record: Option<Record>, line: Option<(&Path, u64)>) {
        let bytes = record.as_ref().map_or(0, |r| r.body.len());
        // One reader at a time, or each would take the same room.
        let _next = match line {
            Some(_) => {
                let next = self.lines.lock().await;
                self.room(bytes).await;
                Some(next)
            }
            None => None,
        };
        let mut seq = self.seq.lock().await;
        if let Some((path, end)) = line {
            let mut m = self.marks.lock().unwrap();
            if !self.counts(&m) {
                return;
            }
            m.sent.push_back(Sent { seq: *seq + 1, bytes, path: path.to_path_buf(), end });
            m.bytes += bytes;
        }
        *seq += 1;
        self.heard.hears(&event, record.as_ref().map(|r| r.id.as_str()));
        self.send(Body::Event(Arrival { seq: *seq, event: Some(event), record, begun: None })).await;
    }

    pub async fn session(&self, session: Session) {
        self.heard.tell(News::Session(session.harness_session.clone()));
        self.send(Body::Session(session)).await;
    }

    pub async fn health(&self, sample: HealthSample) {
        self.heard.sample(sample.clone());
        self.send(Body::Health(sample)).await;
    }

    /// Those that sessions can be of, from now on.
    pub async fn harnesses(&self, names: Vec<String>) {
        self.send(Body::Harnesses(Harnesses { names })).await;
    }

    pub async fn pending(&self, request: PendingRequest) {
        self.heard.tell(News::Request(request.clone()));
        self.send(Body::Pending(request)).await;
    }

    pub async fn pending_closed(&self, session: &str, closed: PendingClosed) {
        self.heard.tell(News::Closed { session: session.into(), closed: closed.clone() });
        self.send(Body::PendingClosed(closed)).await;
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

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v2::RecordKind;

    /// Lines wait where they are until the hub has some of those before them, by their number and by their
    /// size; one alone goes whatever its size.
    #[tokio::test]
    async fn no_more_is_read_than_the_hub_has_room_for() {
        let (outbox, mut rx) = Outbox::new(100);
        outbox.lines_at_most(3, 100);
        let from = outbox.clone();
        tokio::spawn(async move {
            for (n, size) in [40, 60, 10, 500, 1, 1, 1, 1].into_iter().enumerate() {
                let record = Record { kind: RecordKind::Line.into(), id: n.to_string(), body: vec![b'x'; size] };
                from.record("s", record, Vec::new(), 1, Some((Path::new("/t"), n as u64 + 1))).await;
            }
        });
        let mut seen = Vec::new();
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            let mut now = (0, 0);
            while let Ok(NodeMessage { body: Some(Body::Event(a)) }) = rx.try_recv() {
                now = (now.0 + 1, a.seq);
            }
            if now.0 == 0 {
                break;
            }
            seen.push(now.0);
            outbox.acked(now.1);
        }
        assert_eq!(seen, [2, 1, 1, 3, 1]);
        assert_eq!(outbox.acked_to(Path::new("/t")), 8);
    }

    /// Each poll says again how far a file was read: while the hub is away that takes no room, and the hub has
    /// a file to its end once its last line is acknowledged.
    #[tokio::test]
    async fn what_is_said_at_each_poll_takes_no_room() {
        let (outbox, mut rx) = Outbox::new(100);
        outbox.lines_at_most(3, 100);
        let mut line = async |file: &'static str| {
            let record = Record { kind: RecordKind::Line.into(), id: file.into(), body: b"x".to_vec() };
            let sent = outbox.record("s", record, Vec::new(), 1, Some((Path::new(file), 5)));
            tokio::time::timeout(std::time::Duration::from_millis(200), sent).await.expect("there is room");
            let Some(NodeMessage { body: Some(Body::Event(a)) }) = rx.recv().await else { panic!() };
            a.seq
        };
        let first = line("/a").await;
        for _ in 0..200 {
            outbox.read_to(Path::new("/a"), 9);
            outbox.read_to(Path::new("/b"), 7);
        }
        let last = line("/c").await;
        assert_eq!((outbox.acked_to(Path::new("/a")), outbox.acked_to(Path::new("/b"))), (0, 0));
        outbox.acked(first);
        assert_eq!((outbox.acked_to(Path::new("/a")), outbox.acked_to(Path::new("/b"))), (9, 7));
        outbox.acked(last);
        assert_eq!(outbox.acked_to(Path::new("/c")), 5);
    }
}
