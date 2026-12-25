//! What the node said that the hub has not acknowledged, kept in its state directory so that a restart
//! loses none of it: a turn's end, a hook's body and a queue are read from nothing a second time. A
//! harness's lines are, but are kept with the rest, as a turn's end must reach the hub after them.

use std::fs::File;
use std::io::{Seek, Write};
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
}

impl Unacked {
    /// The file and what an earlier run left in it; the end of one it was stopped in is lost.
    pub(crate) fn open(path: Option<&PathBuf>) -> (Self, Vec<Arrival>) {
        let Some(path) = path else { return Default::default() };
        let kept = std::fs::read(path).unwrap_or_default();
        let mut left = kept.as_slice();
        let mut out = Vec::new();
        while !left.is_empty()
            && let Ok(a) = Arrival::decode_length_delimited(&mut left)
        {
            out.push(a);
        }
        let open = std::fs::OpenOptions::new().create(true).append(true).open(path);
        let file = open.map_err(|e| tracing::warn!(file = %path.display(), error = %e, "a restart would lose what the hub has not acknowledged"));
        let mut this = Self { file: file.ok(), len: kept.len() as u64, full: false };
        if out.is_empty() {
            this.clear();
        }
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

    /// Everything is acknowledged.
    pub(crate) fn clear(&mut self) {
        if let Some(f) = self.file.as_mut().filter(|_| self.len > 0) {
            let _ = f.set_len(0).and_then(|()| f.rewind());
        }
        (self.len, self.full) = (0, false);
    }

    fn write(&mut self, bytes: &[u8]) {
        if let Some(f) = &mut self.file
            && f.write_all(bytes).is_ok()
        {
            self.len += bytes.len() as u64;
        }
    }
}

/// Whether it is read again from the harness's own file.
fn again(a: &Arrival) -> bool {
    a.record.as_ref().is_some_and(|r| r.kind() == RecordKind::Line)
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
}
