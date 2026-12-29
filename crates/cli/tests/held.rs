//! What a client is told of a session that it held, over a link as slow as a telephone's and one that breaks: once, and all of it.

#[path = "../../hub/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use common::{HubProc, app, post_hook, say_line, start_node, until};
use saarthi_core::opened::{OpenedListener, OpenedSession};
use saarthi_core::{ContextUsage, Hub, ModelInUse, ModelTotals, QueuedPrompt};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

#[derive(Default)]
struct Told(AtomicUsize);
impl OpenedListener for Told {
    fn on_changed(&self) {
        self.0.fetch_add(1, SeqCst);
    }
    fn on_usage(&self, _: Vec<ModelTotals>) {}
    fn on_context(&self, _: ContextUsage) {}
    fn on_queue(&self, _: Vec<QueuedPrompt>) {}
    fn on_model(&self, _: ModelInUse) {}
    fn on_error(&self, message: String) {
        panic!("the stream ended: {message}");
    }
}

/// A way to the hub that takes so long in each direction, and is there as long as it is open.
async fn far(to: String, takes: Duration, open: watch::Receiver<bool>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = l.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        while let Ok((from, _)) = l.accept().await {
            if !*open.borrow() {
                continue;
            }
            let on = tokio::net::TcpStream::connect(&to).await.unwrap();
            let ((from_r, from_w), (on_r, on_w)) = (from.into_split(), on.into_split());
            for (mut r, mut w) in [(from_r, on_w), (on_r, from_w)] {
                let (tx, mut rx) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
                let (mut reads, mut writes) = (open.clone(), open.clone());
                tokio::spawn(async move {
                    let mut bytes = vec![0; 16 << 10];
                    loop {
                        tokio::select! {
                            n = r.read(&mut bytes) => match n {
                                Ok(n) if n > 0 => drop(tx.send((Instant::now() + takes, bytes[..n].to_vec()))),
                                _ => return,
                            },
                            _ = reads.wait_for(|open| !open) => return,
                        }
                    }
                });
                tokio::spawn(async move {
                    while let Some((at, bytes)) = rx.recv().await {
                        tokio::time::sleep_until(at).await;
                        if !*writes.borrow_and_update() || w.write_all(&bytes).await.is_err() {
                            return;
                        }
                    }
                });
            }
        }
    });
    at
}

fn texts(o: &OpenedSession) -> Vec<usize> {
    o.apply();
    o.view().last_items(10_000).iter().filter_map(|i| i.text.strip_prefix('t')?.parse().ok()).collect()
}

/// Until it has the last, and then as long as nothing more is told.
async fn has(o: &OpenedSession, last: usize) {
    for _ in 0..400 {
        if texts(o).last() == Some(&last) {
            return tokio::time::sleep(Duration::from_millis(400)).await;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("t{last} never came, but {:?}", texts(o).last());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_missed_is_told_once_over_a_slow_link_and_after_one_that_broke() {
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let node = start_node(&addr, "t-node", dir.path(), Duration::from_secs(30)).await;
    post_hook(node.hooks, json!({"hook_event_name": "UserPromptSubmit", "session_id": "s1", "cwd": "/w"}).to_string())
        .await;
    let says = async |numbers: std::ops::Range<usize>| {
        let last = format!("t{}", numbers.end - 1);
        for n in numbers {
            let said = json!({"role": "assistant", "content": [{"type": "text", "text": format!("t{n}")}]});
            let line = json!({"type": "assistant", "uuid": format!("u{n}"), "timestamp": "2026-12-29T00:00:00Z", "message": said});
            say_line(&node.outbox, "s1", line.to_string()).await;
        }
        let direct = app(&addr).session("s1");
        for _ in 0..600 {
            if direct.items().last(1).all().await.is_ok_and(|all| all.last().is_some_and(|i| i.text == last)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("the hub never had {last}");
    };
    says(0..20).await;
    until(&app(&addr).session("s1"), |_| true).await;

    let (open, is) = watch::channel(true);
    let link = far(addr.clone(), Duration::from_millis(150), is).await;
    let core = Hub::connect(format!("http://{link}"), "t-client".into()).await.unwrap();
    let cache = dir.path().join("s1.json").to_string_lossy().into_owned();
    let (held, told) = (OpenedSession::new("s1".into(), false, Some(cache.clone())), Arc::new(Told::default()));
    held.start(core.clone(), told.clone()).await;
    has(&held, 19).await;
    assert_eq!(told.0.load(SeqCst), 1, "a first opening");
    held.stop();
    held.save().unwrap();

    says(20..420).await;
    let (held, told) = (OpenedSession::new("s1".into(), false, Some(cache)), Arc::new(Told::default()));
    held.start(core.clone(), told.clone()).await;
    has(&held, 419).await;
    assert_eq!(told.0.load(SeqCst), 1, "what was missed while it was held");

    open.send(false).unwrap();
    says(420..820).await;
    open.send(true).unwrap();
    has(&held, 819).await;
    assert_eq!(told.0.load(SeqCst), 2, "what was missed while the link was away");
    assert_eq!(texts(&held), (0..820).collect::<Vec<_>>());
    hub.stop();
}
