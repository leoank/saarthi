//! A conversation is written, and read again by the tailer, in the memory of a few of its lines and not of the whole
//! (ADR-0099): the largest seen is 422 MB. In a process of its own, whose allocations are counted.
//!
//! `SAARTHI_RESTORE_MB=422 cargo test -p saarthi-node --test restore_memory -- --nocapture` measures that one.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use saarthi_harness::Place;
use saarthi_harness::claude::Claude;
use saarthi_node::outbox::{Outbox, now_ms};
use saarthi_node::restore::{Job, Notice, Outcome, Source, write};
use saarthi_node::transcript::{TailState, tail};
use saarthi_proto::node::v2::Author;
use serde_json::json;
use tokio::sync::{mpsc, watch};

struct Counted;
static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: the system's allocator, with a count beside it.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        PEAK.fetch_max(NOW.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOCATOR: Counted = Counted;

/// The most memory held at once since `f` began, above what was held then, with how long it took.
macro_rules! peak {
    ($f:expr) => {{
        let (before, began) = (NOW.load(Relaxed), Instant::now());
        PEAK.store(before, Relaxed);
        let done = $f;
        (done, PEAK.load(Relaxed).saturating_sub(before), began.elapsed())
    }};
}

#[tokio::test]
async fn a_long_conversation_is_written_and_read_in_little_memory() {
    let mb: u64 = std::env::var("SAARTHI_RESTORE_MB").map_or(48, |v| v.parse().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("hub");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&file).unwrap());
    let (mut size, mut n) = (0, 0u64);
    while size < mb << 20 {
        // Most lines are short, and one in a hundred is a file or a picture.
        let text = format!("see /old/app/src/main.rs {}", "word ".repeat(if n % 100 == 99 { 80_000 } else { 800 }));
        let line = json!({"type": if n % 2 == 0 { "user" } else { "assistant" }, "uuid": format!("{n:08}-0000-4000-8000-000000000000"),
            "parentUuid": n.checked_sub(1).map(|p| format!("{p:08}-0000-4000-8000-000000000000")), "cwd": "/old/app",
            "sessionId": "old", "message": {"role": "user", "content": [{"type": "text", "text": text}]}});
        size += line.to_string().len() as u64 + 1;
        writeln!(out, "{line}").unwrap();
        n += 1;
    }
    out.into_inner().unwrap();

    let author = Author {
        harness_session: "old".into(),
        cwd: "/old/app".into(),
        project: "-old-app".into(),
        home: "/old".into(),
        config: "/old/.claude".into(),
        ..Default::default()
    };
    let to = Place {
        machine: "this".into(),
        session: "new".into(),
        cwd: "/new/app".into(),
        home: "/new".into(),
        config: "/new/.claude".into(),
        ..Default::default()
    };
    let path = dir.path().join("new.jsonl");
    let until = format!("{:08}-0000-4000-8000-000000000000", n - 1);
    let notice = Notice { id: "notice".into(), at: "2026-12-25T00:00:00Z".into(), text: "Forked.".into() };
    let source = Source { file, authors: vec![(0, author)] };
    let job = Job { path: &path, until: &until, behind: None, notice: Some(notice) };
    let (done, wrote, took) = peak!(write(&Claude, to, &source, job).unwrap());
    let Outcome::Written { lines, held } = done else { panic!("{done:?}") };
    assert_eq!(lines as u64, n);
    println!("{mb} MB, {n} lines: written in {took:?} with {:.1} MB at most", wrote as f64 / 1e6);

    let (outbox, mut rx) = Outbox::new(64);
    outbox.holds(&path, held);
    let (_stop, stopped) = watch::channel(true);
    let state = TailState::new(Arc::new(Claude), now_ms());
    let (told, tasks) = (mpsc::unbounded_channel().1, mpsc::unbounded_channel().0);
    let tailing = tail("new".into(), path, outbox, Duration::from_secs(1), stopped, told, state, tasks);
    let (_, read, took) = peak!(tailing.await);
    println!("read by the tailer in {took:?} with {:.1} MB at most", read as f64 / 1e6);
    let mut sent = 0;
    while let Ok(m) = rx.try_recv() {
        if let Some(saarthi_proto::node::v2::node_message::Body::Event(a)) = m.body {
            sent += usize::from(a.record.is_some());
        }
    }
    assert_eq!(sent, 1, "the notice alone is the hub's to be told");

    // What a line's id costs is all that grows with the length.
    let most = (8 << 20) + n as usize * 200;
    assert!(wrote < most && read < (24 << 20), "{wrote} and {read} bytes");
}
