//! A real node link against a real hub on loopback: events are recorded exactly once across
//! a hub restart (the node buffers and resends) and a node restart (seq keeps increasing,
//! re-read transcript lines are recognised by their id), sessions arrive with the
//! registration, and an unknown token is refused.

mod common;

use std::time::Duration;

use common::{HubProc, say_line, start_node};
use saarthi_hub::db::Db;
use saarthi_node::outbox::{Outbox, now_ms};
use saarthi_proto::event::v2::{Record, RecordKind, fact::Body};
use sqlx::Connection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};

const HOLD: Duration = Duration::from_secs(5);

async fn emit(outbox: &Outbox, n: usize) {
    for i in 0..n {
        let record = Record { kind: RecordKind::Hook.into(), id: format!("{}-{i}", now_ms()), body: "{}".into() };
        outbox.record("s1", record, Vec::new(), 1, None).await;
    }
}

/// Transcript lines `ids` of session `session`, as the tailer sends them.
async fn emit_lines(outbox: &Outbox, session: &str, ids: impl Iterator<Item = usize>) {
    for i in ids {
        say_line(outbox, session, format!(r#"{{"type":"assistant","uuid":"u{i}"}}"#)).await;
    }
}

/// The seqs of what is stored, a session after the other.
async fn seqs(db: &Db) -> Vec<u64> {
    let mut out = Vec::new();
    for id in ["s1", "s2"] {
        out.extend(db.session_events(id, 0, 1000).await.unwrap().iter().map(|(e, _)| e.seq));
    }
    out
}

async fn wait_for(db: &Db, count: usize) -> Vec<u64> {
    for _ in 0..200 {
        let seqs = seqs(db).await;
        if seqs.len() >= count {
            return seqs;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the hub never stored {count} events");
}

#[tokio::test(flavor = "multi_thread")]
async fn events_are_recorded_once_across_hub_and_node_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let db = Db::open(&db_path).await.unwrap();

    let n = start_node(&addr, "t-node", dir.path(), HOLD).await;
    let (outbox, sessions, node) = (n.outbox, n.sessions, n.task);
    let start = serde_json::json!({"hook_event_name": "SessionStart", "session_id": "s1", "cwd": "/w"});
    sessions.apply_hook(&start).await;
    emit(&outbox, 50).await;
    assert_eq!(wait_for(&db, 50).await.len(), 50);

    // The hub goes away; the node keeps its events and resends them when the hub is back.
    hub.stop();
    emit(&outbox, 30).await;
    let (hub, _) = HubProc::start(&db_path, &addr);
    let stored = wait_for(&db, 80).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(seqs(&db).await.len(), 80, "an event was stored twice");
    assert!(stored.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(db.session_ids("test-node").await.unwrap(), ["s1"]);

    // The node restarts with a fresh outbox; its numbering continues above what it sent.
    node.abort();
    let _ = node.await;
    drop(outbox);
    let n = start_node(&addr, "t-node", dir.path(), HOLD).await;
    let (outbox, _sessions, _node) = (n.outbox, n.sessions, n.task);
    emit(&outbox, 20).await;
    assert_eq!(wait_for(&db, 100).await.len(), 100);
    hub.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_node_re_reading_its_transcripts_adds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let db = Db::open(&db_path).await.unwrap();

    let n = start_node(&addr, "t-node", dir.path(), HOLD).await;
    let (outbox, _sessions, node) = (n.outbox, n.sessions, n.task);
    emit_lines(&outbox, "s1", 0..10).await;
    // A forked session repeats a line of its parent; it belongs to both.
    emit_lines(&outbox, "s2", 0..1).await;
    assert_eq!(wait_for(&db, 11).await.len(), 11);

    // The restarted node reads s1 from the start under new seqs, then one new line.
    node.abort();
    let _ = node.await;
    drop(outbox);
    let n = start_node(&addr, "t-node", dir.path(), HOLD).await;
    let (outbox, _sessions, _node) = (n.outbox, n.sessions, n.task);
    emit_lines(&outbox, "s1", 0..11).await;
    assert_eq!(wait_for(&db, 12).await.len(), 12);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(seqs(&db).await.len(), 12);
    hub.stop();
}

#[tokio::test]
async fn an_unknown_token_is_refused_and_records_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let db = Db::open(&db_path).await.unwrap();
    let n = start_node(&addr, "wrong", dir.path(), HOLD).await;
    let (outbox, _sessions, _node) = (n.outbox, n.sessions, n.task);
    emit(&outbox, 5).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(seqs(&db).await.is_empty());
    hub.stop();
}

/// A line with a picture or a document in it runs to megabytes, and one larger than any message may be is
/// said to have stayed behind: neither stops what comes after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_large_line_is_stored_and_one_too_large_is_passed_over() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let db = Db::open(&db_path).await.unwrap();
    let node = start_node(&addr, "t-node", dir.path(), HOLD).await;
    for (id, mb) in [("small", 0), ("large", 9), ("huge", 70), ("after", 0)] {
        let line = serde_json::json!({"type": "user", "uuid": id, "message": {"content": [{"type": "tool_result",
            "tool_use_id": id, "content": "x".repeat(mb << 20)}]}});
        say_line(&node.outbox, "s1", line.to_string()).await;
    }
    wait_for(&db, 4).await;
    let events = db.session_events("s1", 0, 9).await.unwrap();
    let records: Vec<&str> = events.iter().map(|(e, _)| e.from_record.as_str()).collect();
    assert_eq!(records, ["small", "large", "", "after"]);
    let said: Vec<String> = events[2]
        .0
        .facts
        .iter()
        .filter_map(|f| match &f.body {
            Some(Body::Item(i)) => Some(i.text.clone()),
            _ => None,
        })
        .collect();
    assert!(said.iter().any(|t| t.contains("70 MB")), "{said:?}");
    hub.stop();
}

/// What the database will not take is set aside, said in its session, and passed over: an event, and a
/// session's state too, as the node registers with it and as it reports it.
#[tokio::test(flavor = "multi_thread")]
async fn an_event_that_cannot_be_stored_is_set_aside_and_stops_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let db = Db::open(&db_path).await.unwrap();
    let mut c = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(&db_path)).await.unwrap();
    for (table, column) in [("records", "name"), ("sessions", "cwd")] {
        let refuse = format!(
            "CREATE TRIGGER no_{table} BEFORE INSERT ON {table} WHEN new.{column} = 'bad'
             BEGIN SELECT RAISE(ABORT, 'refused for a test'); END"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(refuse)).execute(&mut c).await.unwrap();
    }
    let node = start_node(&addr, "t-node", dir.path(), HOLD).await;
    let hook =
        |id: &str, cwd: &str| serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": id, "cwd": cwd});
    node.sessions.apply_hook(&hook("s2", "bad")).await;
    for id in ["one", "bad", "two", "three"] {
        say_line(&node.outbox, "s1", format!(r#"{{"type":"user","uuid":"{id}"}}"#)).await;
    }
    let lines = async |wanted: &[&str]| {
        for _ in 0..200 {
            let events = db.session_events("s1", 0, 99).await.unwrap();
            let lines: Vec<String> =
                events.iter().map(|(e, _)| e.from_record.clone()).filter(|r| !r.is_empty()).collect();
            if lines == wanted {
                return events;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("never {wanted:?}");
    };
    lines(&["one", "two", "three"]).await;
    let aside = db.set_aside().await.unwrap();
    assert_eq!(aside.iter().map(|a| (a.node.as_str(), a.session.as_str())).collect::<Vec<_>>(), [("test-node", "s1")]);
    assert!(aside[0].why.contains("refused for a test"), "{}", aside[0].why);

    // A node that registers with such a session is linked all the same.
    node.task.abort();
    let again = start_node(&addr, "t-node", dir.path(), HOLD).await;
    again.sessions.apply_hook(&hook("s2", "bad")).await;
    say_line(&again.outbox, "s1", r#"{"type":"user","uuid":"four"}"#.into()).await;
    let events = lines(&["one", "two", "three", "four"]).await;
    let told = |e: &(saarthi_proto::event::v2::Event, Option<Record>)| {
        e.0.facts.iter().any(|f| matches!(&f.body, Some(Body::Item(i)) if i.text.contains("could not be stored")))
    };
    assert_eq!(events.iter().filter(|e| told(e)).count(), 1, "{events:?}");
    hub.stop();
}

/// A node that goes in the middle of a backlog sends the rest again, and what was stored of it by then is
/// known: whoever follows the session has all of it, in order, on the stream they have.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_has_every_event_though_the_link_breaks_as_they_are_stored() {
    use saarthi_proto::control::v1::{StreamSessionRequest, control_service_client::ControlServiceClient};
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let db = Db::open(&db_path).await.unwrap();
    let node = start_node(&addr, "t-node", dir.path(), HOLD).await;
    let start = serde_json::json!({"hook_event_name": "SessionStart", "session_id": "s1", "cwd": "/w"});
    node.sessions.apply_hook(&start).await;
    say_line(&node.outbox, "s1", r#"{"type":"user","uuid":"first"}"#.into()).await;
    wait_for(&db, 1).await;
    let node_id = db.node_id("test-node").await.unwrap().unwrap();
    let mut c = ControlServiceClient::connect(format!("http://{addr}")).await.unwrap();
    let r = StreamSessionRequest { node_id, session_id: "s1".into(), ..Default::default() };
    let mut stream = c.stream_session(common::req(r)).await.unwrap().into_inner();

    let mut link = node;
    for round in 0..4 {
        let sending = tokio::spawn({
            let outbox = link.outbox.clone();
            async move {
                for i in 0..200 {
                    say_line(&outbox, "s1", format!(r#"{{"type":"user","uuid":"r{round}-{i}"}}"#)).await;
                }
            }
        });
        let had = seqs(&db).await.len();
        while seqs(&db).await.len() < had + 20 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        link.task.abort();
        sending.abort();
        link = start_node(&addr, "t-node", dir.path(), HOLD).await;
        link.sessions.apply_hook(&start).await;
        say_line(&link.outbox, "s1", format!(r#"{{"type":"user","uuid":"end{round}"}}"#)).await;
        while !db.has_line("s1", &format!("end{round}")).await.unwrap() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    let stored = seqs(&db).await;
    let mut told = vec![];
    while told.last() != stored.last() {
        let e = tokio::time::timeout(Duration::from_secs(10), stream.message()).await.expect("all of it");
        told.push(e.unwrap().unwrap().seq);
    }
    assert_eq!(told[1..], stored, "0 is where it begins");
    hub.stop();
}

/// A damaged database is no fault of what comes: nothing is set aside or acknowledged, and the node keeps it.
#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_database_takes_nothing_for_stored() {
    use std::io::{Seek, SeekFrom, Write};
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("hub.db");
    let db = Db::open(&db_path).await.unwrap();
    let (node, _) = db.register_node("test-node", "0", 1).await.unwrap();
    db.close().await;
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", db_path.display())).await.unwrap();
    let sql = "SELECT rootpage FROM sqlite_schema WHERE name = 'records_by_name'";
    let page: i64 = sqlx::query_scalar(sql).fetch_one(&pool).await.unwrap();
    let size: i64 = sqlx::query_scalar("PRAGMA page_size").fetch_one(&pool).await.unwrap();
    pool.close().await;
    let mut file = std::fs::File::options().write(true).open(&db_path).unwrap();
    file.seek(SeekFrom::Start(((page - 1) * size) as u64)).unwrap();
    file.write_all(&vec![0xAB; size as usize]).unwrap();
    drop(file);

    let (hub, addr) = HubProc::start(&db_path, "127.0.0.1:0");
    let n = start_node(&addr, "t-node", dir.path(), Duration::from_secs(1)).await;
    for i in 0..5 {
        say_line(&n.outbox, "s1", format!(r#"{{"type":"user","uuid":"u{i}"}}"#)).await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let db = Db::open(&db_path).await.unwrap();
    assert_eq!(db.set_aside().await.unwrap().len(), 0);
    assert_eq!(db.register_node("test-node", "0", 2).await.unwrap(), (node, 0), "nothing is acknowledged");
    hub.stop();
}

/// A node of 0.29, whose service has another name, is told what to do, in the words that it logs.
#[tokio::test(flavor = "multi_thread")]
async fn a_node_of_029_is_told_to_upgrade() {
    use saarthi_proto::node::v2::{SessionTranscriptRequest, node_service_client::NodeServiceClient};
    use tonic::body::Body;
    #[derive(Clone)]
    struct Of029(tonic::transport::Channel);
    impl tower_service::Service<http::Request<Body>> for Of029 {
        type Response = http::Response<Body>;
        type Error = tonic::transport::Error;
        type Future = <tonic::transport::Channel as tower_service::Service<http::Request<Body>>>::Future;
        fn poll_ready(&mut self, cx: &mut std::task::Context<'_>) -> std::task::Poll<Result<(), Self::Error>> {
            self.0.poll_ready(cx)
        }
        fn call(&mut self, mut request: http::Request<Body>) -> Self::Future {
            *request.uri_mut() = request.uri().to_string().replace("node.v2", "node.v1").parse().unwrap();
            self.0.call(request)
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let (hub, addr) = HubProc::start(&dir.path().join("hub.db"), "127.0.0.1:0");
    let channel = tonic::transport::Endpoint::new(format!("http://{addr}")).unwrap().connect().await.unwrap();
    let asked = NodeServiceClient::new(Of029(channel)).session_transcript(SessionTranscriptRequest::default()).await;
    let e = asked.err().unwrap();
    assert_eq!(e.code(), tonic::Code::Unimplemented);
    assert!(e.message().contains("upgrade saarthi-node"), "{e}");
    hub.stop();
}
