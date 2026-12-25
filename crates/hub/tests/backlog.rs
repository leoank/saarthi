//! A node that comes back with a large buffer resends it on one link. It used to resend the
//! whole buffer before reading any of the hub's acks: the acks piled up until the link
//! broke, about eleven thousand events in, and the node reconnected and broke again, so a
//! node with a big backlog (rogue's ran to 26,000 after a restart re-read its transcripts)
//! flapped for days.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{HubProc, req, say_line, start_node};
use saarthi_hub::db::Db;
use saarthi_node::link;
use saarthi_node::outbox::Outbox;
use saarthi_node::pending::Pending;
use saarthi_node::sessions::Sessions;
use saarthi_proto::control::v1::control_service_client::ControlServiceClient;
use saarthi_proto::control::v1::{
    ListNodesRequest, ListSessionsRequest, ListShellsRequest, SetKeepAwakeRequest, WatchRequest, update,
};

const EVENTS: usize = 30_000;

/// A node on `dir` that keeps at most `buffer_cap` unacknowledged events, its task, and what an earlier run
/// kept in its state there when `state` says so.
fn node(
    addr: &str,
    dir: &std::path::Path,
    buffer_cap: usize,
    state: bool,
) -> (Outbox, Arc<Sessions>, tokio::task::JoinHandle<()>) {
    let (outbox, rx) = Outbox::new(1024);
    ["s1", "s2", "late"].iter().for_each(|s| outbox.ids().bind(s, s));
    if state {
        outbox.remember_in(dir.join("transcripts.json"));
    }
    let sessions = Arc::new(Sessions::new(dir.join(".claude"), outbox.clone(), Duration::from_millis(20), Vec::new()));
    let pending = Pending::new(outbox.clone());
    let dialled = saarthi_node::hub_client::HubClient::new(format!("http://{addr}").into(), "t-node".into());
    let parts = common::parts(&dialled, &sessions, &pending);
    let cfg = link::Config {
        hub: dialled.clone(),
        name: "test-node".into(),
        buffer_cap,
        unacked: state.then(|| dir.join("unacked")),
        asked: None,
        terminal: None,
        shells: Default::default(),
    };
    let task = tokio::spawn(link::run(cfg, rx, parts));
    (outbox, sessions, task)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_backlog_is_resent_on_one_link() {
    let dir = tempfile::tempdir().unwrap();
    // A port with no hub on it yet: the node buffers everything until there is one.
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let (outbox, _, _) = node(&addr, dir.path(), 100_000, false);
    for i in 0..EVENTS {
        say_line(&outbox, "s1", format!(r#"{{"type":"user","uuid":"u{i}"}}"#)).await;
    }

    let db_path = dir.path().join("hub.db");
    let (hub, _) = HubProc::start(&db_path, &addr);
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    // Watch first, then wait for the node: any disconnect after it joined shows here.
    let mut watch = c.watch(req(WatchRequest::default())).await.unwrap().into_inner();
    loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if nodes.iter().any(|n| n.connected) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let dropped = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    tokio::spawn({
        let dropped = dropped.clone();
        async move {
            while let Ok(Some(u)) = watch.message().await {
                if let Some(update::Body::Node(n)) = u.body
                    && !n.connected
                {
                    dropped.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
        }
    });

    let db = Db::open(&db_path).await.unwrap();
    let mut stored = 0;
    for _ in 0..600 {
        stored = db.session_events("s1", 0, EVENTS + 1).await.unwrap().len();
        if stored == EVENTS {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(stored, EVENTS, "the backlog never arrived whole");
    assert_eq!(dropped.load(std::sync::atomic::Ordering::SeqCst), 0, "the link broke while resending");
    hub.stop();
}

/// How fast a link drains over loopback, new lines and then the same lines again (what a
/// restarted node resends), each phase timed to a last event stored behind it
/// (EXP-20261216-jbnhg2). A probe, not a check: `cargo test -p saarthi-hub --test backlog
/// -- --ignored --nocapture resend_rate`.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn resend_rate() {
    const N: usize = 20_000;
    let dir = tempfile::tempdir().unwrap();
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let db_path = dir.path().join("hub.db");
    let (hub, _) = HubProc::start(&db_path, &addr);
    let (outbox, _, _) = node(&addr, dir.path(), 100_000, false);
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db_path.display())).await.unwrap();
    // about the average transcript line on rogue (3.1 KB)
    let pad = "x".repeat(3_000);
    let stored = |id: &'static str| {
        let pool = pool.clone();
        async move {
            let deadline = std::time::Instant::now() + Duration::from_secs(600);
            while std::time::Instant::now() < deadline {
                let n: i64 = sqlx::query_scalar("SELECT count(*) FROM records WHERE name = ?1")
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                if n > 0 {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            panic!("{id} never stored");
        }
    };
    for (phase, end) in [("new", "end-new"), ("duplicate", "end-dup")] {
        let t = std::time::Instant::now();
        for i in 0..N {
            say_line(&outbox, "s1", format!(r#"{{"type":"user","uuid":"u{i}","pad":"{pad}"}}"#)).await;
        }
        say_line(&outbox, "s1", format!(r#"{{"type":"user","uuid":"{end}"}}"#)).await;
        stored(end).await;
        let s = t.elapsed().as_secs_f64();
        println!("{phase}: {N} events in {s:.2} s = {:.0}/s", N as f64 / s);
    }
    hub.stop();
}

/// What is not an event goes ahead of a backlog of them: a session's state queued behind
/// thirty thousand events reaches the hub while most of them have still to come, as a
/// command's answer must (an account switch's answer once came after the hub stopped waiting).
#[tokio::test(flavor = "multi_thread")]
async fn a_session_overtakes_a_backlog_of_events() {
    let dir = tempfile::tempdir().unwrap();
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let (outbox, _, _) = node(&addr, dir.path(), 100_000, false);
    let pad = "x".repeat(1_000);
    for i in 0..EVENTS {
        say_line(&outbox, "s1", format!(r#"{{"type":"user","uuid":"u{i}","pad":"{pad}"}}"#)).await;
    }

    let db_path = dir.path().join("hub.db");
    let (hub, _) = HubProc::start(&db_path, &addr);
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    // Once linked, with the backlog on its way: a session's state, which is not buffered.
    while !c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes.iter().any(|n| n.connected) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    outbox
        .session(saarthi_proto::event::v1::Session {
            harness_session: "late".into(),
            cwd: "/tmp".into(),
            ..Default::default()
        })
        .await;
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db_path.display())).await.unwrap();
    for _ in 0..600 {
        let listed = c.list_sessions(req(ListSessionsRequest::default())).await.unwrap().into_inner().sessions;
        if listed.iter().any(|s| s.id == "late") {
            let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM events").fetch_one(&pool).await.unwrap();
            assert!((stored as usize) < EVENTS / 2, "the session came after {stored} of {EVENTS} events");
            hub.stop();
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the session never reached the hub");
}

/// The hub's id of its one node, once linked.
async fn linked(c: &mut ControlServiceClient<tonic::transport::Channel>) -> String {
    loop {
        let nodes = c.list_nodes(req(ListNodesRequest {})).await.unwrap().into_inner().nodes;
        if let Some(n) = nodes.into_iter().find(|n| n.connected) {
            return n.id;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A command's answer overtakes the backlog too, one the link carries out itself as much as a
/// probe's: of fifty thousand events it comes before the first tenth is stored, within a second
/// on a machine with nothing else to do.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_is_answered_ahead_of_a_backlog() {
    const QUEUED: usize = 50_000;
    let dir = tempfile::tempdir().unwrap();
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(5)).await;
    let pad = "x".repeat(1_000);
    for i in 0..QUEUED {
        say_line(&node.outbox, "s1", format!(r#"{{"type":"user","uuid":"u{i}","pad":"{pad}"}}"#)).await;
    }
    let db_path = dir.path().join("hub.db");
    let (hub, _) = HubProc::start(&db_path, &addr);
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = linked(&mut c).await;
    let asked = std::time::Instant::now();
    let r = c.set_keep_awake(req(SetKeepAwakeRequest { node_id, on: false })).await;
    let took = asked.elapsed();
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db_path.display())).await.unwrap();
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM events").fetch_one(&pool).await.unwrap();
    assert!(r.unwrap().into_inner().ok);
    eprintln!("answered after {took:?}, with {stored} of {QUEUED} events stored");
    // Counted in events, as a loaded machine is slow at both; the time is a stop for one that
    // stands still.
    assert!((stored as usize) < QUEUED / 10, "answered after {took:?}, with {stored} of {QUEUED} events stored");
    assert!(took < Duration::from_secs(5), "answered after {took:?}, with {stored} of {QUEUED} events stored");
    hub.stop();
}

/// A command that takes its time holds up the commands behind it, which run in the order the
/// hub sent them, and nothing else: the node's events, more than its outbox holds, go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_command_keeps_the_order_and_does_not_stop_the_link() {
    const EVENTS: usize = 3_000;
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let node = start_node(&addr, "t-node", &dir.path().join(".claude"), Duration::from_secs(5)).await;
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let node_id = linked(&mut c).await;
    // A shell holder that takes the call and says nothing, in the place of the node's.
    while !node.shells.exists() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    std::fs::remove_file(&node.shells).unwrap();
    let silent = tokio::net::UnixListener::bind(&node.shells).unwrap();

    let slow = tokio::spawn({
        let (mut c, node_id) = (c.clone(), node_id.clone());
        async move { c.list_shells(req(ListShellsRequest { node_id })).await }
    });
    let (held, _) = silent.accept().await.unwrap();
    let next = tokio::spawn({
        let (mut c, node_id) = (c.clone(), node_id.clone());
        async move { c.set_keep_awake(req(SetKeepAwakeRequest { node_id, on: false })).await }
    });

    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db_path.display())).await.unwrap();
    let flows = async {
        for i in 0..EVENTS {
            say_line(&node.outbox, "s1", format!(r#"{{"type":"user","uuid":"u{i}"}}"#)).await;
        }
        while sqlx::query_scalar::<_, i64>("SELECT count(*) FROM events").fetch_one(&pool).await.unwrap()
            < EVENTS as i64
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), flows).await.expect("the link stood still while a command ran");
    assert!(!slow.is_finished(), "the holder answered");
    assert!(!next.is_finished(), "a command overtook the one before it");
    drop((held, silent));
    slow.await.unwrap().unwrap_err();
    assert!(next.await.unwrap().unwrap().into_inner().ok);
    hub.stop();
}

/// A session's transcript of `lines` in `dir`, and the hook that tells a node of it.
fn transcript(dir: &std::path::Path, id: &str, lines: std::ops::Range<usize>) -> serde_json::Value {
    use std::io::Write;
    let path = dir.join(format!(".claude/projects/-w/{id}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    for i in lines {
        let line = serde_json::json!({"type": "user", "uuid": format!("{id}-{i}"), "sessionId": id, "cwd": "/w",
            "message": {"content": format!("line {i}")}});
        writeln!(file, "{line}").unwrap();
    }
    serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": id, "cwd": "/w", "transcript_path": path})
}

/// Waits until the hub's record at `db` has all of `lines` of a session, in order and none missing.
async fn whole(db: &Db, own: &str, lines: usize) {
    let mut had = Vec::new();
    for _ in 0..200 {
        let sessions = db.history(i64::MAX, 99, &Default::default()).await.unwrap();
        if let Some((s, ..)) = sessions.iter().find(|(s, ..)| s.harness_session == own) {
            let rows = db.transcript(&s.id, 0, 10_000).await.unwrap();
            let id = |raw: &str| {
                serde_json::from_str::<serde_json::Value>(raw).unwrap()["uuid"].as_str().unwrap().to_string()
            };
            had = rows.iter().map(|(_, raw)| id(raw)).collect();
            if had.len() == lines {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(had, (0..lines).map(|i| format!("{own}-{i}")).collect::<Vec<_>>());
}

/// A node with more lines than it keeps, met by a hub that was away, leaves none out: it does not read on
/// until the hub has some of them.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_buffer_costs_no_line_of_a_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let hook = transcript(dir.path(), "s1", 0..500);
    let (outbox, sessions, _task) = node(&addr, dir.path(), 20, true);
    sessions.apply_hook(&hook).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let db_path = dir.path().join("hub.db");
    let (hub, _) = HubProc::start(&db_path, &addr);
    let db = Db::open(&db_path).await.unwrap();
    whole(&db, "s1", 500).await;
    all_acked(&outbox, &hook).await;
    hub.stop();
}

/// The files of a hub's database, as they are there.
fn db_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    ["hub.db", "hub.db-wal", "hub.db-shm"].iter().map(|f| dir.join(f)).filter(|f| f.exists()).collect()
}

/// The hub's database is `kept` again, what was copied of it before; or none, when nothing was.
fn put_back(dir: &std::path::Path, kept: &std::path::Path) {
    db_files(dir).iter().for_each(|f| std::fs::remove_file(f).unwrap());
    for f in db_files(kept) {
        std::fs::copy(&f, dir.join(f.file_name().unwrap())).unwrap();
    }
}

/// The hook that ends the session `hook` told of.
fn end_of(hook: &serde_json::Value) -> serde_json::Value {
    let mut end = hook.clone();
    end["hook_event_name"] = "SessionEnd".into();
    end
}

/// Waits until the node knows that the hub has all of the transcript `hook` names.
async fn all_acked(outbox: &Outbox, hook: &serde_json::Value) {
    let path = std::path::Path::new(hook["transcript_path"].as_str().unwrap());
    let size = std::fs::metadata(path).unwrap().len();
    for _ in 0..1000 {
        if outbox.acked_to(path) >= size {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{} is not acknowledged", path.display());
}

/// A hub whose database is an earlier one, a backup put back, has less than the node was told it has: the
/// node sends that again, of the sessions that ended since too, whether it ran on or was started anew. What
/// was said while the hub was away comes after what was lost, and what no transcript has after the lines.
#[tokio::test(flavor = "multi_thread")]
async fn a_hub_put_back_to_an_earlier_day_is_sent_what_it_lost() {
    for restarted in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("hub.db");
        let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
        let (outbox, sessions, task) = node(&addr, dir.path(), 1000, true);
        let live = transcript(dir.path(), "live", 0..3);
        sessions.apply_hook(&live).await;
        all_acked(&outbox, &live).await;
        hub.stop();
        // The backup, with its `-wal`.
        let kept = tempfile::tempdir().unwrap();
        db_files(dir.path()).iter().for_each(|f| {
            std::fs::copy(f, kept.path().join(f.file_name().unwrap())).unwrap();
        });

        let (hub, _) = HubProc::start(&db_path, &addr);
        transcript(dir.path(), "live", 3..6);
        // One that began and ended since.
        let over = transcript(dir.path(), "over", 0..4);
        sessions.apply_hook(&over).await;
        sessions.apply_hook(&end_of(&over)).await;
        all_acked(&outbox, &live).await;
        all_acked(&outbox, &over).await;
        outbox.save();
        hub.stop();
        put_back(dir.path(), kept.path());

        // Both sessions go on meanwhile, and another begins and ends.
        transcript(dir.path(), "live", 6..8);
        let meanwhile = transcript(dir.path(), "meanwhile", 0..4);
        sessions.apply_hook(&meanwhile).await;
        sessions.apply_hook(&end_of(&meanwhile)).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let notice = saarthi_proto::event::v2::Item { id: "said".into(), ..Default::default() };
        let notice = saarthi_harness::wire::fact(saarthi_proto::event::v2::fact::Body::Item(notice));
        outbox.said("live", vec![notice]).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut again = None;
        if restarted {
            task.abort();
            let (_, sessions, task) = node(&addr, dir.path(), 1000, true);
            sessions.apply_hook(&live).await;
            again = Some((sessions, task));
        }
        let (hub, _) = HubProc::start(&db_path, &addr);
        let db = Db::open(&db_path).await.unwrap();
        whole(&db, "live", 8).await;
        whole(&db, "over", 4).await;
        whole(&db, "meanwhile", 4).await;
        // And it goes on.
        transcript(dir.path(), "live", 8..10);
        whole(&db, "live", 10).await;
        let sessions = db.history(i64::MAX, 99, &Default::default()).await.unwrap();
        let id = &sessions.iter().find(|(s, ..)| s.harness_session == "live").unwrap().0.id;
        let events = db.session_events(id, 0, 1000).await.unwrap();
        let said = |e: &saarthi_proto::event::v2::Event| format!("{:?}", e.facts).contains("\"said\"");
        let at = events.iter().position(|(e, _)| said(e)).expect("what no transcript has is kept");
        let line = events.iter().position(|(_, r)| r.as_ref().is_some_and(|r| r.id == "live-7")).unwrap();
        assert!(at > line, "said before the lines it came after");
        hub.stop();
        drop(again);
    }
}

/// A transcript that gets shorter, or is another than it was from some line on, is read and sent anew: what is
/// written next is not taken for what was there before.
#[tokio::test(flavor = "multi_thread")]
async fn a_transcript_that_is_rewritten_loses_nothing_that_comes_after() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let (outbox, sessions, _task) = node(&addr, dir.path(), 1000, true);
    let db = Db::open(&db_path).await.unwrap();
    let (mut lines, mut hook) = (0, serde_json::Value::Null);
    // Cut and looked at before more is written, and cut and gone on with between two looks.
    for looked in [true, false] {
        hook = transcript(dir.path(), "s1", lines..lines + 6);
        lines += 6;
        sessions.apply_hook(&hook).await;
        whole(&db, "s1", lines).await;
        all_acked(&outbox, &hook).await;
        let path = std::path::Path::new(hook["transcript_path"].as_str().unwrap());
        let text = std::fs::read_to_string(path).unwrap();
        let kept: Vec<&str> = text.lines().take(lines - 3).collect();
        let cut = kept.join("\n") + "\n";
        if looked {
            std::fs::write(path, cut).unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
            transcript(dir.path(), "s1", lines..lines + 2);
        } else {
            let line = |i| {
                text.lines().next().unwrap().replace("s1-0", &format!("s1-{i}")).replace("line 0", &format!("line {i}"))
            };
            let more: String = (lines..lines + 8).map(|i| line(i) + "\n").collect();
            let new = path.with_extension("new");
            std::fs::write(&new, cut + &more).unwrap();
            std::fs::rename(new, path).unwrap();
        }
        lines += if looked { 2 } else { 8 };
        whole(&db, "s1", lines).await;
    }
    all_acked(&outbox, &hook).await;
    hub.stop();
}

/// Marks that cannot be read, empty after a machine lost its power or spoilt, are not those of a first start:
/// what is owed is looked for as far back as a node has run here.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_that_cannot_read_its_marks_sends_everything_again() {
    for spoilt in ["", "{\"acked_seq\": 17"] {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("hub.db");
        let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        let (_, sessions, task) = node(&addr, dir.path(), 1000, true);
        let hook = transcript(dir.path(), "over", 0..100);
        sessions.apply_hook(&hook).await;
        sessions.apply_hook(&end_of(&hook)).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        task.abort();
        std::fs::write(dir.path().join("transcripts.json"), spoilt).unwrap();
        let _ = std::fs::remove_file(dir.path().join("unacked"));
        let _again = node(&addr, dir.path(), 1000, true);
        let (hub, _) = HubProc::start(&db_path, &addr);
        whole(&Db::open(&db_path).await.unwrap(), "over", 100).await;
        hub.stop();
    }
}

/// What waits for the hub is what a slow link carries in seconds: the next line of a session that runs goes
/// behind it, whoever's it is.
#[tokio::test(flavor = "multi_thread")]
async fn little_is_queued_ahead_of_a_line_that_comes_now() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let hook = transcript(dir.path(), "s1", 0..1);
    let mut file = std::fs::File::options().append(true).open(hook["transcript_path"].as_str().unwrap()).unwrap();
    for i in 0..200 {
        let line = serde_json::json!({"type": "user", "uuid": format!("big-{i}"), "message": {"content": "x".repeat(100_000)}});
        writeln!(file, "{line}").unwrap();
    }
    let (_outbox, sessions, _task) = node("127.0.0.1:1", dir.path(), 1000, true);
    sessions.apply_hook(&hook).await;
    let waits = || std::fs::metadata(dir.path().join("unacked")).map_or(0, |m| m.len());
    // However long it takes to begin, and then as much as it reads in a while.
    for _ in 0..600 {
        if waits() >= 500_000 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(700)).await;
    let waits = waits();
    assert!((500_000..3_000_000).contains(&waits), "{waits} bytes wait");
}

/// The marks are saved now and then, and what waits for the hub is forgotten as it is acknowledged. A node
/// that is killed between the two, and then meets a hub of a moment between, sends what that lacks first.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_killed_before_it_saved_its_marks_sends_in_order_to_a_hub_put_back() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let (outbox, sessions, task) = node(&addr, dir.path(), 1000, true);
    sessions.apply_hook(&transcript(dir.path(), "s1", 0..3)).await;
    all_acked(&outbox, &transcript(dir.path(), "s1", 0..0)).await;
    let kept = tempfile::tempdir().unwrap();
    db_files(dir.path()).iter().for_each(|f| {
        std::fs::copy(f, kept.path().join(f.file_name().unwrap())).unwrap();
    });
    all_acked(&outbox, &transcript(dir.path(), "s1", 3..6)).await;
    hub.stop();
    let hook = transcript(dir.path(), "s1", 6..8);
    tokio::time::sleep(Duration::from_millis(200)).await;
    task.abort();
    put_back(dir.path(), kept.path());
    let (_outbox, sessions, _task) = node(&addr, dir.path(), 1000, true);
    sessions.apply_hook(&hook).await;
    let (hub, _) = HubProc::start(&db_path, &addr);
    whole(&Db::open(&db_path).await.unwrap(), "s1", 8).await;
    hub.stop();
}

/// After a while back on 0.29, a hub that has all of that time's numbers and nothing of the time before it is
/// sent that: the node of 0.29 left marks of its own, which say that the hub has it.
#[tokio::test(flavor = "multi_thread")]
async fn a_record_moved_again_after_a_while_on_029_is_sent_what_it_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let (outbox, _, task) = {
        let (outbox, sessions, task) = node(&addr, dir.path(), 1000, true);
        for (id, ends) in [("live", false), ("over", true)] {
            let hook = transcript(dir.path(), id, 0..4);
            sessions.apply_hook(&hook).await;
            if ends {
                sessions.apply_hook(&end_of(&hook)).await;
            }
            all_acked(&outbox, &hook).await;
        }
        (outbox, sessions, task)
    };
    outbox.save();
    task.abort();
    hub.stop();
    assert!(!dir.path().join("transcripts-acked.json").exists(), "a node of 0.29 would believe it");

    put_back(dir.path(), std::path::Path::new("/nowhere"));
    let live = transcript(dir.path(), "live", 4..6);
    let path = std::path::Path::new(live["transcript_path"].as_str().unwrap());
    let theirs = serde_json::json!({ path.to_str().unwrap(): std::fs::metadata(path).unwrap().len() });
    std::fs::write(dir.path().join("transcripts-acked.json"), theirs.to_string()).unwrap();
    let db = Db::open(&db_path).await.unwrap();
    db.register_node("test-node", "0", 1).await.unwrap();
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db_path.display())).await.unwrap();
    let now = saarthi_node::outbox::now_ms() * 1000;
    sqlx::query("UPDATE nodes SET last_seq = ?1").bind(now).execute(&pool).await.unwrap();
    pool.close().await;

    let (_outbox, sessions, _task) = node(&addr, dir.path(), 1000, true);
    sessions.apply_hook(&live).await;
    let (hub, _) = HubProc::start(&db_path, &addr);
    whole(&db, "live", 6).await;
    whole(&db, "over", 4).await;
    hub.stop();
}

/// A session that ended while its lines waited is sent whole, by the node that ran then or the next; and so
/// is one that no node heard of, as it ran while none did, or as a node of 0.29 had it in memory when it was
/// stopped for good. One of long before the first node here is left alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_ended_before_the_hub_had_it_is_sent_whole() {
    for restarted in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("hub.db");
        let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        let ago = |id: &str, secs: u64| {
            let hook = transcript(dir.path(), id, 0..3);
            let file = std::fs::File::options().append(true).open(hook["transcript_path"].as_str().unwrap()).unwrap();
            file.set_modified(std::time::SystemTime::now() - Duration::from_secs(secs)).unwrap();
        };
        ago("long-ago", 7200);
        ago("unsent", 60);
        std::fs::write(dir.path().join("transcripts-acked.json"), "{}").unwrap();
        let (_outbox, sessions, task) = node(&addr, dir.path(), 200, true);
        let waiting = transcript(dir.path(), "waiting", 0..500);
        sessions.apply_hook(&waiting).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        sessions.apply_hook(&end_of(&waiting)).await;
        let mut again = None;
        if restarted {
            task.abort();
            transcript(dir.path(), "unheard-of", 0..4);
            again = Some(node(&addr, dir.path(), 200, true));
        }
        let (hub, _) = HubProc::start(&db_path, &addr);
        let db = Db::open(&db_path).await.unwrap();
        whole(&db, "waiting", 500).await;
        whole(&db, "unsent", 3).await;
        if restarted {
            whole(&db, "unheard-of", 4).await;
        }
        let sessions = db.history(i64::MAX, 99, &Default::default()).await.unwrap();
        assert!(sessions.iter().all(|(s, ..)| s.harness_session != "long-ago"));
        hub.stop();
        drop(again);
    }
}

/// What is to be sent again is known to a node that is stopped in the middle of it.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_new_hub_lacks_is_sent_though_the_node_restarts_meanwhile() {
    const SESSIONS: usize = 8;
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let (outbox, sessions, task) = node(&addr, dir.path(), 100, true);
    for i in 0..SESSIONS {
        let hook = transcript(dir.path(), &format!("e{i}"), 0..400);
        sessions.apply_hook(&hook).await;
        sessions.apply_hook(&end_of(&hook)).await;
        all_acked(&outbox, &hook).await;
    }
    outbox.save();
    hub.stop();
    put_back(dir.path(), std::path::Path::new("/nowhere"));
    let (hub, _) = HubProc::start(&db_path, &addr);
    let db = Db::open(&db_path).await.unwrap();
    let mut running = task;
    // Twice, once a few more of them are there.
    for some in [2, 4] {
        for _ in 0..1000 {
            if db.history(i64::MAX, 99, &Default::default()).await.unwrap().len() >= some {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        running.abort();
        running = node(&addr, dir.path(), 100, true).2;
    }
    for i in 0..SESSIONS {
        whole(&db, &format!("e{i}"), 400).await;
    }
    hub.stop();
}

/// A node whose clock is behind what it once numbered by, and that lost its state, numbers above what the hub
/// has of it: below, all it says would be taken for known.
#[tokio::test(flavor = "multi_thread")]
async fn a_clock_that_went_back_costs_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let db = Db::open(&db_path).await.unwrap();
    db.register_node("test-node", "0", 1).await.unwrap();
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db_path.display())).await.unwrap();
    let ahead = 4_000_000_000_000_000i64;
    sqlx::query("UPDATE nodes SET last_seq = ?1").bind(ahead).execute(&pool).await.unwrap();
    let (_outbox, sessions, _task) = node(&addr, dir.path(), 1000, true);
    sessions.apply_hook(&transcript(dir.path(), "s1", 0..5)).await;
    whole(&db, "s1", 5).await;
    transcript(dir.path(), "s1", 5..7);
    whole(&db, "s1", 7).await;
    let last: i64 = sqlx::query_scalar("SELECT last_seq FROM nodes").fetch_one(&pool).await.unwrap();
    assert!(last > ahead);
    hub.stop();
}
