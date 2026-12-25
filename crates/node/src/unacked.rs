//! What the node said that the hub has not acknowledged, kept in its state directory so that a restart
//! loses none of it: a turn's end, a hook's body and a queue are read from nothing a second time. A
//! harness's lines are, but are kept with the rest, as a turn's end must reach the hub after them.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

use saarthi_proto::event::v2::RecordKind;
use saarthi_proto::node::v2::Arrival;
use saarthi_proto::prost::Message;

/// How large the file grows. Past it only what cannot be read again is kept, as when a node first
/// meets a hub and has every transcript to send.
const MOST: u64 = 64 << 20;

/// Only added to while something is unacknowledged, and emptied once nothing is.
#[derive(Default)]
pub(crate) struct Unacked {
    file: Option<File>,
    len: u64,
    /// The file is full: lines are left out from here on.
    full: bool,
    /// The number up to which the hub acknowledged everything. The file begins with it, as one that holds
    /// nothing: what is in it follows on that, and a hub that has less lacks something in between.
    pub(crate) acked: u64,
}

impl Unacked {
    /// The file and what an earlier run left in it; the end of one it was stopped in is lost, and cut off,
    /// or what is added would be read as the rest of it.
    pub(crate) fn open(path: Option<&PathBuf>) -> (Self, Vec<Arrival>) {
        let Some(path) = path else { return Default::default() };
        let kept = std::fs::read(path).unwrap_or_default();
        let mut left = kept.as_slice();
        let mut out = Vec::new();
        let mut whole = 0;
        // Zeros, as a lost write can leave, would read as empty ones.
        while left.first().is_some_and(|len| *len > 0)
            && let Ok(a) = Arrival::decode_length_delimited(&mut left)
        {
            out.push(a);
            whole = kept.len() - left.len();
        }
        if whole < kept.len() {
            tracing::warn!(file = %path.display(), bytes = kept.len() - whole, "the end of what the hub has not acknowledged was not written whole and is lost");
        }
        let open = std::fs::OpenOptions::new().create(true).append(true).open(path);
        let file = open.map_err(|e| tracing::warn!(file = %path.display(), error = %e, "a restart would lose what the hub has not acknowledged"));
        let mut this = Self { file: file.ok(), len: whole as u64, full: false, acked: 0 };
        if out.first().is_some_and(|a: &Arrival| a.event.is_none() && a.record.is_none()) {
            this.acked = out.remove(0).seq;
        }
        this.cut();
        (this, out)
    }

    /// Keeps one more; `all` is everything unacknowledged, it included.
    pub(crate) fn add<'a>(&mut self, a: &Arrival, all: impl Iterator<Item = &'a Arrival>) {
        if self.full && again(a) {
            return;
        }
        let bytes = a.encode_length_delimited_to_vec();
        if self.len + bytes.len() as u64 <= MOST {
            return self.write(&bytes);
        }
        // Lines go first; what is left may still be too much, and then the oldest does.
        let kept: Vec<Vec<u8>> = all.filter(|a| !again(a)).map(|a| a.encode_length_delimited_to_vec()).collect();
        self.clear();
        self.full = true;
        let mut size: usize = kept.iter().map(Vec::len).sum();
        let kept = kept.into_iter().skip_while(|a| {
            let over = size as u64 > MOST / 2;
            size -= a.len();
            over
        });
        self.write(&kept.flatten().collect::<Vec<u8>>());
    }

    /// Keeps these and no other, as their numbers have changed or some of them are read again.
    pub(crate) fn again<'a>(&mut self, all: impl Iterator<Item = &'a Arrival> + Clone) {
        self.clear();
        for (n, a) in all.clone().enumerate() {
            self.add(a, all.clone().take(n + 1));
        }
    }

    /// Everything is acknowledged.
    pub(crate) fn clear(&mut self) {
        (self.len, self.full) = (0, false);
        self.cut();
    }

    /// Leaves in the file what was written whole.
    fn cut(&mut self) {
        // One that cannot be cut is added to no more: what follows would not be read.
        if self.file.as_mut().is_some_and(|f| f.set_len(self.len).is_err()) {
            tracing::warn!("a restart would lose what the hub has not acknowledged: its file cannot be written");
            self.file = None;
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        if self.len == 0 && self.acked > 0 {
            let from = Arrival { seq: self.acked, ..Default::default() }.encode_length_delimited_to_vec();
            return self.append(&[&from, bytes].concat());
        }
        self.append(bytes);
    }

    fn append(&mut self, bytes: &[u8]) {
        let Some(f) = &mut self.file else { return };
        match f.write_all(bytes) {
            Ok(()) => self.len += bytes.len() as u64,
            Err(e) => {
                tracing::warn!(error = %e, "a restart would lose an event that the hub has not acknowledged");
                self.cut();
            }
        }
    }
}

/// Whether it is read again from the harness's own file.
pub(crate) fn again(a: &Arrival) -> bool {
    a.record.as_ref().is_some_and(|r| matches!(r.kind(), RecordKind::Line | RecordKind::Agent))
}

#[cfg(test)]
mod tests {
    use super::*;
    use saarthi_proto::event::v2::Record;

    fn arrival(seq: u64, kind: RecordKind, size: usize) -> Arrival {
        let record = Record { kind: kind.into(), id: seq.to_string(), body: vec![b'x'; size] };
        Arrival { seq, record: Some(record), ..Default::default() }
    }

    #[test]
    fn what_was_not_acknowledged_is_there_after_a_restart_and_the_rest_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().join("unacked"));
        let (mut kept, before) = Unacked::open(path.as_ref());
        assert!(before.is_empty());
        let two = [arrival(1, RecordKind::Line, 5), arrival(2, RecordKind::Hook, 5)];
        two.iter().for_each(|a| kept.add(a, two.iter()));
        // Stopped in the middle of a third.
        kept.write(&arrival(3, RecordKind::Hook, 100).encode_length_delimited_to_vec()[..50]);
        let (mut kept, before) = Unacked::open(path.as_ref());
        assert_eq!(before, two);
        kept.clear();
        assert!(Unacked::open(path.as_ref()).1.is_empty());
        // What is kept after others were acknowledged says up to where.
        kept.acked = 2;
        kept.add(&two[1], two[1..].iter());
        let (kept, before) = Unacked::open(path.as_ref());
        assert_eq!((kept.acked, before.as_slice()), (2, &two[1..]));
    }

    #[test]
    fn it_grows_no_further_than_its_bound_and_gives_up_the_lines_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().join("unacked"));
        let (mut kept, _) = Unacked::open(path.as_ref());
        let mut all = Vec::new();
        for seq in 0..20 {
            all.push(arrival(seq, if seq % 5 == 0 { RecordKind::Hook } else { RecordKind::Line }, 5 << 20));
            kept.add(all.last().unwrap(), all.iter());
        }
        assert!(std::fs::metadata(path.as_ref().unwrap()).unwrap().len() <= MOST);
        let left: Vec<u64> = Unacked::open(path.as_ref()).1.iter().map(|a| a.seq).collect();
        assert_eq!(left, [0, 5, 10, 15]);
    }

    /// The end one was stopped in is cut off, so that what comes after it is read whole; and so is the part
    /// of one that a full disk took.
    #[test]
    fn what_is_kept_after_a_torn_end_is_read_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("unacked");
        let seqs = |of: &[Arrival]| of.iter().map(|a| a.seq).collect::<Vec<_>>();
        let hook = |seq| arrival(seq, RecordKind::Hook, 100);
        let torn = &arrival(2, RecordKind::Line, 1000).encode_length_delimited_to_vec()[..500];
        // Zeros too, as a machine that lost its power can leave where a write was to be.
        for left in [torn, &[0u8; 64][..]] {
            let (mut kept, _) = Unacked::open(Some(&path));
            kept.add(&hook(1), [hook(1)].iter());
            let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
            file.write_all(left).unwrap();
            let (mut kept, before) = Unacked::open(Some(&path));
            assert_eq!(before, [hook(1)]);
            for seq in 3..9 {
                kept.add(&hook(seq), [hook(seq)].iter());
            }
            let (mut kept, before) = Unacked::open(Some(&path));
            assert_eq!(seqs(&before), [1, 3, 4, 5, 6, 7, 8]);
            // A write that failed half way.
            file.write_all(torn).unwrap();
            kept.cut();
            kept.add(&hook(9), [hook(9)].iter());
            let (mut kept, before) = Unacked::open(Some(&path));
            assert_eq!(seqs(&before), [1, 3, 4, 5, 6, 7, 8, 9]);
            kept.clear();
        }
    }
}
